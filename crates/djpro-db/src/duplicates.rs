//! Central de duplicatas (spec §7.5): detecção, ignorar grupo e o registro de resolução.
//!
//! Níveis implementados agora:
//! - **Idêntico**: mesmo conteúdo, confirmado pelo hash de todos os bytes (`file_hash`);
//! - **Versão?**: mesmo artista e título com conteúdo diferente (só avisa).
//!
//! "Mesmo áudio" e "Mesma música" dependem do `audio_hash` e da fingerprint (módulo de
//! assinatura) e entram quando esse módulo existir.
//!
//! Resolver manda as cópias para a lixeira do SO (feito pelo app) e registra aqui uma ação
//! `file_op` com o caminho de cada arquivo. Ela entra na pilha de desfazer; quem restaura os
//! arquivos é o app, e este módulo só atualiza o banco.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::{ActionId, TrackId},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::{
    Result,
    history::{NewAction, record_in},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    Identical,
    SameAudio,
    SameSong,
    Version,
}

impl Level {
    fn key(self) -> &'static str {
        match self {
            Self::Identical => "identical",
            Self::SameAudio => "same_audio",
            Self::SameSong => "same_song",
            Self::Version => "version",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub id: TrackId,
    pub rel_path: String,
    #[serde(skip)]
    pub path: PathBuf,
    /// Pasta de origem (raiz da fonte), para o usuário distinguir cópias.
    pub source: String,
    pub format: String,
    pub bitrate: Option<u32>,
    pub file_size: i64,
    pub rating: u8,
    pub genre: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    /// Quantos campos de metadado estão preenchidos.
    pub filled: u8,
    /// A regra de escolha sugere manter esta.
    pub keep: bool,
    #[serde(skip)]
    created_at: i64,
    #[serde(skip)]
    pub file_hash: Option<String>,
    #[serde(skip)]
    audio_hash: Option<String>,
    #[serde(skip)]
    fingerprint: Vec<u32>,
}

impl Member {
    /// Membro mínimo para testes de quem consome os grupos (o app).
    #[doc(hidden)]
    #[must_use]
    pub fn for_test(id: i64, keep: bool) -> Self {
        Self {
            id: TrackId(id),
            rel_path: format!("{id}.wav"),
            path: PathBuf::from(format!("/x/{id}.wav")),
            source: "/x".into(),
            format: "wav".into(),
            bitrate: None,
            file_size: 10,
            rating: 0,
            genre: None,
            title: None,
            artist: None,
            filled: 0,
            keep,
            created_at: id,
            file_hash: None,
            audio_hash: None,
            fingerprint: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub key: String,
    pub level: Level,
    pub members: Vec<Member>,
    /// Bytes que sobram ao manter só uma (soma dos tamanhos menos o do mantido).
    pub recoverable_bytes: i64,
    /// Dá para "converter para MP3 320 e manter só ele": é a mesma música (ou o mesmo áudio) em
    /// arquivos de formato ou qualidade diferentes (inclusive só MP3 com bitrates diferentes).
    pub convertible: bool,
}

/// Impressão digital do que a busca de duplicatas lê: muda quando uma faixa é adicionada,
/// editada, sumida, reanalisada ou tem o hash calculado, e quando um grupo é ignorado ou uma
/// fonte é excluída. Com a mesma chave o resultado da busca é o mesmo, então dá para reaproveitar
/// o anterior sem refazer a comparação das fingerprints.
pub fn state_key(conn: &Connection) -> Result<String> {
    Ok(conn.query_row(
        "SELECT (SELECT count(*) FROM track) || ':' || (SELECT coalesce(max(updated_at), 0) FROM track)
             || ':' || (SELECT coalesce(sum(updated_at), 0) FROM track)
             || ':' || (SELECT count(*) FROM track_signature) || ':' || (SELECT coalesce(max(computed_at), 0) FROM track_signature)
             || ':' || (SELECT coalesce(max(file_hash_at), 0) FROM track_signature)
             || ':' || (SELECT count(*) FROM duplicate_ignored) || ':' || (SELECT coalesce(max(at), 0) FROM duplicate_ignored)
             || ':' || (SELECT coalesce(group_concat(id), '') FROM source WHERE excluded = 1)
             || ':' || (SELECT coalesce(max(id), 0) FROM history_action)",
        [],
        |r| r.get(0),
    )?)
}

/// Grava o hash completo de uma faixa (quando o arquivo lido não bate com o hash guardado, o
/// guardado estava velho: com o valor novo a faixa sai do grupo de idênticas em vez de ficar
/// presa nele).
pub fn store_file_hash(conn: &Connection, id: TrackId, hash: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO track_signature (track_id, module_version, file_hash, file_hash_at, computed_at)
         VALUES (?1, 'none', ?2, ?3, ?3)
         ON CONFLICT (track_id) DO UPDATE SET file_hash = excluded.file_hash,
            file_hash_at = excluded.file_hash_at",
        params![id.0, hash, now],
    )?;
    Ok(())
}

/// Calcula (ou atualiza) o hash completo dos candidatos a duplicata idêntica: arquivos que já
/// compartilham tamanho e hash rápido. `hasher` lê o arquivo inteiro. Arquivos ilegíveis são
/// ignorados. Devolve quantos hashes foram calculados.
pub fn ensure_file_hashes(
    conn: &Connection,
    now: i64,
    hasher: &dyn Fn(&Path) -> std::io::Result<String>,
) -> Result<usize> {
    let mut stmt = conn.prepare(
        "SELECT t.id, s.root_path, t.rel_path
         FROM track t
         JOIN source s ON s.id = t.source_id
         LEFT JOIN track_signature g ON g.track_id = t.id
         WHERE t.status != 'missing' AND t.quick_hash IS NOT NULL AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
           AND (g.file_hash IS NULL OR coalesce(g.file_hash_at, 0) < coalesce(t.mtime, 0))
           AND EXISTS (SELECT 1 FROM track o
                       WHERE o.id != t.id AND o.status != 'missing'
                         AND o.quick_hash = t.quick_hash AND o.file_size = t.file_size)",
    )?;
    let todo: Vec<(i64, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    // Leitura em ordem de caminho: em HD/pendrive isso evita saltos de uma pasta para outra.
    let mut todo = todo;
    todo.sort_by(|a, b| (&a.1, &a.2).cmp(&(&b.1, &b.2)));
    let mut done = 0;
    for (id, root, rel) in todo {
        match hasher(&Path::new(&root).join(&rel)) {
            Ok(hash) => {
                store_file_hash(conn, TrackId(id), &hash, now)?;
                done += 1;
            }
            Err(e) => tracing::warn!(faixa = id, erro = %e, "não foi possível calcular o hash"),
        }
    }
    Ok(done)
}

/// Pontuação da regra de escolha (maior = melhor): qualidade, mais metadados, mais antiga.
///
/// Quando o áudio é o mesmo (idêntico ou mesmo áudio) a qualidade não muda nada, então quem tem
/// **mais metadados** vem primeiro; nos demais níveis a qualidade manda.
fn score(level: Level, m: &Member) -> (u32, u32, i64, i64) {
    let quality = match m.format.as_str() {
        "wav" | "aiff" | "flac" => 1_000_000,
        _ => m.bitrate.unwrap_or(128),
    };
    let filled = u32::from(m.filled);
    match level {
        Level::Identical | Level::SameAudio => (filled, quality, -m.created_at, -m.id.0),
        Level::SameSong | Level::Version => (quality, filled, -m.created_at, -m.id.0),
    }
}

/// Chave de comparação de artista/título: minúsculas, só letras e números.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn group_key(level: Level, members: &[Member]) -> String {
    let mut ids: Vec<i64> = members.iter().map(|m| m.id.0).collect();
    ids.sort_unstable();
    let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
    format!("{}:{}", level.key(), ids.join(","))
}

fn finish(level: Level, mut members: Vec<Member>) -> Group {
    let best = members
        .iter()
        .enumerate()
        .max_by_key(|(_, m)| score(level, m))
        .map_or(0, |(i, _)| i);
    for (i, m) in members.iter_mut().enumerate() {
        m.keep = i == best;
    }
    let total: i64 = members.iter().map(|m| m.file_size).sum();
    let kept = members.get(best).map_or(0, |m| m.file_size);
    members.sort_by_key(|m| std::cmp::Reverse(score(level, m)));
    Group {
        convertible: matches!(level, Level::SameSong | Level::SameAudio),
        key: group_key(level, &members),
        level,
        recoverable_bytes: total - kept,
        members,
    }
}

fn load_members(conn: &Connection) -> Result<Vec<Member>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, s.root_path, t.rel_path, t.format, t.bitrate, coalesce(t.file_size, 0),
            t.rating, g.name, t.title, t.artist, t.created_at, sig.file_hash, sig.audio_hash,
            sig.fingerprint,
            (t.title IS NOT NULL) + (t.artist IS NOT NULL) + (t.album IS NOT NULL)
              + (t.genre_id IS NOT NULL) + (t.bpm IS NOT NULL) + (t.musical_key IS NOT NULL)
              + (t.year IS NOT NULL)
         FROM track t
         JOIN source s ON s.id = t.source_id
         LEFT JOIN genre g ON g.id = t.genre_id
         LEFT JOIN track_signature sig ON sig.track_id = t.id
         WHERE t.status != 'missing' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY t.id",
    )?;
    let rows = stmt.query_map([], |r| {
        let root: String = r.get(1)?;
        let rel: String = r.get(2)?;
        Ok(Member {
            id: TrackId(r.get(0)?),
            path: Path::new(&root).join(&rel),
            source: root,
            rel_path: rel,
            format: r.get(3)?,
            bitrate: r.get(4)?,
            file_size: r.get(5)?,
            rating: r.get(6)?,
            genre: r.get(7)?,
            title: r.get(8)?,
            artist: r.get(9)?,
            created_at: r.get(10)?,
            file_hash: r.get(11)?,
            audio_hash: r.get(12)?,
            fingerprint: r
                .get::<_, Option<Vec<u8>>>(13)?
                .map_or_else(Vec::new, |b| decode_fp(&b)),
            filled: r.get(14)?,
            keep: false,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Fingerprint em bytes (u32 little-endian) → itens.
#[must_use]
pub fn decode_fp(b: &[u8]) -> Vec<u32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect()
}

/// Fingerprints guardadas das faixas (vazia quando a assinatura ainda não foi calculada), na
/// ordem pedida.
pub fn fingerprints(conn: &Connection, ids: &[TrackId]) -> Result<Vec<(TrackId, Vec<u32>)>> {
    let mut stmt = conn.prepare("SELECT fingerprint FROM track_signature WHERE track_id = ?1")?;
    ids.iter()
        .map(|id| {
            let fp: Option<Vec<u8>> = stmt.query_row([id.0], |r| r.get(0)).optional()?.flatten();
            Ok((*id, fp.map_or_else(Vec::new, |b| decode_fp(&b))))
        })
        .collect()
}

/// Itens → bytes para guardar no banco.
#[must_use]
pub fn encode_fp(fp: &[u32]) -> Vec<u8> {
    fp.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Fração mínima da faixa que precisa coincidir para ser "a mesma música" (spec §7.5).
pub const SAME_SONG_COVERAGE: f32 = 0.9;

fn find_root(p: &mut [usize], x: usize) -> usize {
    let mut r = x;
    while p[r] != r {
        r = p[r];
    }
    let mut c = x;
    while p[c] != r {
        let next = p[c];
        p[c] = r;
        c = next;
    }
    r
}

/// Agrupa por fingerprint: candidatos pelo prefixo de 16 bits dos itens (índice invertido, para
/// não comparar todos com todos) e confirmação com `similar`. Devolve o grupo de cada membro.
fn cluster_by_fingerprint(
    all: &[Member],
    similar: &dyn Fn(&[u32], &[u32]) -> f32,
) -> Vec<Option<usize>> {
    let with_fp: Vec<usize> = (0..all.len())
        .filter(|&i| !all[i].fingerprint.is_empty())
        .collect();
    let keys: Vec<Vec<u16>> = with_fp
        .iter()
        .map(|&i| {
            #[allow(clippy::cast_possible_truncation)]
            let mut k: Vec<u16> = all[i]
                .fingerprint
                .iter()
                .map(|&x| (x >> 16) as u16)
                .collect();
            k.sort_unstable();
            k.dedup();
            k
        })
        .collect();
    // Prefixo de 16 bits → faixas que o têm (vetor direto: sem hash a cada consulta).
    let mut index: Vec<Vec<usize>> = vec![Vec::new(); 1 << 16];
    for (n, ks) in keys.iter().enumerate() {
        for &k in ks {
            index[usize::from(k)].push(n);
        }
    }

    let mut parent: Vec<usize> = (0..with_fp.len()).collect();
    // Contador por faixa em vez de um `HashMap` por faixa: é o laço mais quente da busca
    // (faixas × prefixos × tamanho da lista) e o vetor evita o custo do hash em cada acerto.
    let mut hits: Vec<u32> = vec![0; with_fp.len()];
    let mut touched: Vec<usize> = Vec::new();
    for n in 0..with_fp.len() {
        for k in &keys[n] {
            // Prefixos que aparecem em muitas faixas (silêncio) não ajudam a achar candidatos.
            let list = &index[usize::from(*k)];
            if list.len() > 200 {
                continue;
            }
            // As listas estão em ordem crescente: só interessam as faixas depois de `n`.
            let from = list.partition_point(|&m| m <= n);
            for &m in &list[from..] {
                if hits[m] == 0 {
                    touched.push(m);
                }
                hits[m] += 1;
            }
        }
        for m in touched.drain(..) {
            let h = std::mem::take(&mut hits[m]) as usize;
            let shorter = keys[n].len().min(keys[m].len());
            if h * 10 < shorter {
                continue;
            }
            let (a, b) = (&all[with_fp[n]].fingerprint, &all[with_fp[m]].fingerprint);
            if similar(a, b) >= SAME_SONG_COVERAGE {
                let (ra, rb) = (find_root(&mut parent, n), find_root(&mut parent, m));
                parent[ra] = rb;
            }
        }
    }
    let mut out = vec![None; all.len()];
    for (n, &i) in with_fp.iter().enumerate() {
        out[i] = Some(find_root(&mut parent, n));
    }
    out
}

/// Quantos valores distintos (não nulos) `f` extrai dos membros.
fn distinct(members: &[&Member], f: impl Fn(&Member) -> Option<&String>) -> usize {
    let mut seen: Vec<&String> = members.iter().filter_map(|m| f(m)).collect();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

/// Todos os membros têm o valor e é o mesmo.
fn all_same(members: &[&Member], f: impl Fn(&Member) -> Option<&String> + Copy) -> bool {
    members.iter().all(|m| f(m).is_some()) && distinct(members, f) == 1
}

fn rank(l: Level) -> u8 {
    match l {
        Level::Identical => 0,
        Level::SameAudio => 1,
        Level::SameSong => 2,
        Level::Version => 3,
    }
}

/// Um grupo cujos membros estão todos num grupo de nível mais amplo (ex.: as cópias idênticas
/// dentro de um grupo de "mesma música") é omitido: o usuário decide uma vez só. Grupos de
/// "versão?" são só um aviso e nunca escondem os demais.
fn drop_nested(groups: &mut Vec<Group>) {
    let sets: Vec<(Level, std::collections::HashSet<i64>)> = groups
        .iter()
        .map(|g| (g.level, g.members.iter().map(|m| m.id.0).collect()))
        .collect();
    let mut i = 0;
    groups.retain(|_| {
        let (level, ids) = &sets[i];
        i += 1;
        !sets.iter().any(|(other, o)| {
            *other != Level::Version && rank(*other) > rank(*level) && ids.is_subset(o)
        })
    });
}

/// Grupos de duplicatas abertos (sem os ignorados), os que mais liberam espaço primeiro.
///
/// Chame [`ensure_file_hashes`] antes para confirmar as idênticas. `similar` compara duas
/// fingerprints (0.0 a 1.0; ver `djpro_analysis::signature::coverage`).
///
/// Cada conjunto aparece só no nível mais específico: um grupo de nível menor que seria apenas
/// cópias idênticas de um grupo maior é omitido.
pub fn find_groups(
    conn: &Connection,
    similar: &dyn Fn(&[u32], &[u32]) -> f32,
) -> Result<Vec<Group>> {
    find_groups_and_auto(conn, similar).map(|(groups, _)| groups)
}

/// Os grupos de áudio igual (idêntico e mesmo áudio), mesmo os que ficam escondidos dentro de um
/// grupo de "mesma música". É o que a resolução automática pode aplicar sem conferir à mão.
/// Sem comparar fingerprints: é rápido. Os ignorados ficam de fora.
pub fn find_auto_groups(conn: &Connection) -> Result<Vec<Group>> {
    let all = load_members(conn)?;
    auto_groups(conn, &all)
}

fn auto_groups(conn: &Connection, all: &[Member]) -> Result<Vec<Group>> {
    let mut groups = equal_audio_groups(all);
    drop_nested(&mut groups);
    drop_ignored(conn, &mut groups)?;
    sort_groups(&mut groups);
    Ok(groups)
}

/// Níveis 1 e 2: mesmo conteúdo e mesmo áudio.
fn equal_audio_groups(all: &[Member]) -> Vec<Group> {
    let mut groups = Vec::new();

    // 1. Idêntico: mesmo conteúdo.
    let mut by_hash: BTreeMap<&str, Vec<&Member>> = BTreeMap::new();
    for m in all {
        if let Some(h) = &m.file_hash {
            by_hash.entry(h).or_default().push(m);
        }
    }
    for members in by_hash.into_values().filter(|v| v.len() > 1) {
        groups.push(finish(
            Level::Identical,
            members.into_iter().cloned().collect(),
        ));
    }

    // 2. Mesmo áudio: mesmo PCM em arquivos diferentes (tags, capa, container).
    let mut by_audio: BTreeMap<&str, Vec<&Member>> = BTreeMap::new();
    for m in all {
        if let Some(h) = &m.audio_hash {
            by_audio.entry(h).or_default().push(m);
        }
    }
    for members in by_audio.into_values().filter(|v| v.len() > 1) {
        if !all_same(&members, |m| m.file_hash.as_ref()) {
            groups.push(finish(
                Level::SameAudio,
                members.into_iter().cloned().collect(),
            ));
        }
    }
    groups
}

fn drop_ignored(conn: &Connection, groups: &mut Vec<Group>) -> Result<()> {
    let ignored: std::collections::HashSet<String> = conn
        .prepare("SELECT group_key FROM duplicate_ignored")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    groups.retain(|g| !ignored.contains(&g.key));
    Ok(())
}

fn sort_groups(groups: &mut [Group]) {
    groups.sort_by(|a, b| {
        b.recoverable_bytes
            .cmp(&a.recoverable_bytes)
            .then_with(|| a.key.cmp(&b.key))
    });
}

/// Como [`find_groups`], e junto os grupos de [`find_auto_groups`] com a mesma carga do banco
/// (as fingerprints são a parte pesada de ler).
pub fn find_groups_and_auto(
    conn: &Connection,
    similar: &dyn Fn(&[u32], &[u32]) -> f32,
) -> Result<(Vec<Group>, Vec<Group>)> {
    let all = load_members(conn)?;
    let auto = auto_groups(conn, &all)?;
    let mut groups = equal_audio_groups(&all);

    // 3. Mesma música: fingerprints que coincidem em ≥ 90% da duração.
    let cluster = cluster_by_fingerprint(&all, similar);
    let mut by_cluster: BTreeMap<usize, Vec<&Member>> = BTreeMap::new();
    for (i, c) in cluster.iter().enumerate() {
        if let Some(c) = c {
            by_cluster.entry(*c).or_default().push(&all[i]);
        }
    }
    for members in by_cluster.into_values().filter(|v| v.len() > 1) {
        // Só vale com áudios diferentes: o mesmo áudio já aparece nos níveis anteriores.
        if distinct(&members, |m| m.audio_hash.as_ref()) > 1 {
            groups.push(finish(
                Level::SameSong,
                members.into_iter().cloned().collect(),
            ));
        }
    }

    // 4. Possível versão: mesmo artista e título, sem relação de áudio.
    let mut by_song: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, m) in all.iter().enumerate() {
        if let (Some(a), Some(t)) = (&m.artist, &m.title) {
            let key = (norm(a), norm(t));
            if !key.0.is_empty() && !key.1.is_empty() {
                by_song.entry(key).or_default().push(i);
            }
        }
    }
    for idx in by_song.into_values().filter(|v| v.len() > 1) {
        let members: Vec<&Member> = idx.iter().map(|&i| &all[i]).collect();
        let same_cluster = idx
            .iter()
            .all(|&i| cluster[i].is_some() && cluster[i] == cluster[idx[0]]);
        if all_same(&members, |m| m.file_hash.as_ref())
            || all_same(&members, |m| m.audio_hash.as_ref())
            || same_cluster
        {
            continue;
        }
        groups.push(finish(
            Level::Version,
            members.into_iter().cloned().collect(),
        ));
    }

    drop_nested(&mut groups);
    drop_ignored(conn, &mut groups)?;
    sort_groups(&mut groups);
    Ok((groups, auto))
}

/// O que identifica uma faixa da biblioteca para comparar com arquivos de fora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexRow {
    pub quick_hash: Option<String>,
    pub file_size: i64,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub format: String,
    pub bitrate: Option<u32>,
}

/// Índice da biblioteca (faixas presentes) para "verificar pasta antes de importar".
pub fn library_index(conn: &Connection) -> Result<Vec<IndexRow>> {
    let mut stmt = conn.prepare(
        "SELECT quick_hash, coalesce(file_size, 0), artist, title, format, bitrate
         FROM track WHERE status != 'missing' AND source_id NOT IN (SELECT id FROM source WHERE excluded = 1)",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(IndexRow {
                quick_hash: r.get(0)?,
                file_size: r.get(1)?,
                artist: r.get(2)?,
                title: r.get(3)?,
                format: r.get(4)?,
                bitrate: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Chave de artista/título comparável (a mesma da detecção de versões).
#[must_use]
pub fn song_key(artist: &str, title: &str) -> Option<(String, String)> {
    let k = (norm(artist), norm(title));
    (!k.0.is_empty() && !k.1.is_empty()).then_some(k)
}

/// Marca um grupo como ignorado (não volta a aparecer, a menos que ganhe um membro novo).
pub fn ignore(conn: &Connection, key: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO duplicate_ignored (group_key, at) VALUES (?1, ?2)",
        params![key, now],
    )?;
    Ok(())
}

/// Desfaz [`ignore`].
pub fn unignore(conn: &Connection, key: &str) -> Result<()> {
    conn.execute("DELETE FROM duplicate_ignored WHERE group_key = ?1", [key])?;
    Ok(())
}

/// Registra a resolução de um grupo: as faixas `trashed` (já na lixeira) saem da biblioteca
/// (`status = 'missing'`) e a ação `file_op` entra na pilha de desfazer.
pub fn record_trashed(
    conn: &mut Connection,
    kept: TrackId,
    trashed: &[(TrackId, PathBuf)],
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionId>> {
    let args = format!(r#"{{"count":{},"kept":{}}}"#, trashed.len(), kept.0);
    record_trashed_as(
        conn,
        trashed,
        origin,
        now,
        ("history-dup-resolve", &args, "duplicates"),
    )
}

/// Como [`record_trashed`], para qualquer tela que mande faixas para a lixeira: `describe` é a
/// chave da descrição no histórico, os argumentos dela (JSON) e a tela de origem.
pub fn record_trashed_as(
    conn: &mut Connection,
    trashed: &[(TrackId, PathBuf)],
    origin: &Origin,
    now: i64,
    describe: (&str, &str, &str),
) -> Result<Option<ActionId>> {
    if trashed.is_empty() {
        return Ok(None);
    }
    let tx = conn.transaction()?;
    let mut changes = Vec::new();
    {
        let mut upd =
            tx.prepare("UPDATE track SET status = 'missing', updated_at = ?2 WHERE id = ?1")?;
        for (id, _) in trashed {
            upd.execute(params![id.0, now])?;
            changes.push(Change {
                entity: Entity::Track,
                entity_id: id.0,
                field: "status".into(),
                old_value: Some("ok".into()),
                new_value: Some("missing".into()),
            });
        }
    }
    let (key, args, screen) = describe;
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::FileOp,
            origin,
            description_key: key,
            description_args_json: Some(args),
            screen: Some(screen),
            at_unix: now,
        },
        &changes,
    )?;
    {
        let mut ins = tx.prepare(
            "INSERT INTO file_op (action_id, op, src_path, state, at) VALUES (?1, 'trash', ?2, 'done', ?3)",
        )?;
        for (_, path) in trashed {
            ins.execute(params![action.0, path.to_string_lossy(), now])?;
        }
    }
    tx.commit()?;
    Ok(Some(action))
}

/// Faixas marcadas em "Para revisar" cujo arquivo ainda conta como presente, com o caminho
/// completo. É o que o "Limpar" manda para a lixeira.
pub fn review_tracks(conn: &Connection) -> Result<Vec<(TrackId, PathBuf)>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, s.root_path, t.rel_path FROM track t JOIN source s ON s.id = t.source_id
         WHERE t.review = 1 AND t.status != 'missing' ORDER BY t.id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                TrackId(r.get(0)?),
                Path::new(&r.get::<_, String>(1)?).join(r.get::<_, String>(2)?),
            ))
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(rows)
}

/// Operação de arquivo registrada numa ação: a faixa, o caminho e o tipo (`trash` = foi para a
/// lixeira; `create` = arquivo criado pelo app, como um MP3 convertido).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOp {
    /// Faixa afetada (lixeira e conversão); `None` em exportações, que criam cópias fora da
    /// biblioteca.
    pub track: Option<TrackId>,
    pub path: PathBuf,
    pub op: String,
}

/// Arquivos de uma ação de arquivos. As linhas de `file_op` e as alterações de status são
/// gravadas na mesma ordem, então casam por posição.
pub fn action_files(conn: &Connection, action: ActionId) -> Result<Vec<FileOp>> {
    let tracks: Vec<TrackId> = conn
        .prepare("SELECT entity_id FROM change_log WHERE action_id = ?1 AND field = 'status' ORDER BY id")?
        .query_map([action.0], |r| Ok(TrackId(r.get(0)?)))?
        .collect::<Result<_, _>>()?;
    let ops: Vec<(String, PathBuf)> = conn
        .prepare(
            "SELECT op, coalesce(src_path, dst_path) FROM file_op WHERE action_id = ?1 ORDER BY id",
        )?
        .query_map([action.0], |r| {
            Ok((
                r.get::<_, String>(0)?,
                PathBuf::from(r.get::<_, String>(1)?),
            ))
        })?
        .collect::<Result<_, _>>()?;
    Ok(ops
        .into_iter()
        .enumerate()
        .map(|(i, (op, path))| FileOp {
            track: tracks.get(i).copied(),
            path,
            op,
        })
        .collect())
}

/// Id da ação de arquivos mais recente ainda ativa (`undone = false`) ou a próxima a refazer.
pub fn next_file_action(conn: &Connection, redo: bool) -> Result<Option<ActionId>> {
    if crate::edit::next_kind(conn, redo)?.as_deref() != Some("file_op") {
        return Ok(None);
    }
    let sql = if redo {
        "SELECT id FROM history_action WHERE undone_at IS NOT NULL AND kind = 'file_op'
           AND id > coalesce((SELECT max(id) FROM history_action WHERE undone_at IS NULL
                              AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist')), 0)
         ORDER BY undone_at DESC, id ASC LIMIT 1"
    } else {
        "SELECT id FROM history_action WHERE undone_at IS NULL AND kind = 'file_op'
         ORDER BY id DESC LIMIT 1"
    };
    Ok(conn.query_row(sql, [], |r| Ok(ActionId(r.get(0)?))).ok())
}

/// Dá baixa no desfazer/refazer de uma ação de arquivos. `undone` diz se a ação ficou
/// desfeita; `present` diz se os arquivos da ação existem agora (um desfazer de lixeira os
/// traz de volta; um desfazer de criação os remove). Devolve as faixas afetadas.
pub fn set_files_state(
    conn: &mut Connection,
    action: ActionId,
    undone: bool,
    present: bool,
    now: i64,
) -> Result<Vec<TrackId>> {
    let tx = conn.transaction()?;
    let tracks: Vec<TrackId> = tx
        .prepare("SELECT entity_id FROM change_log WHERE action_id = ?1 AND field = 'status'")?
        .query_map([action.0], |r| Ok(TrackId(r.get(0)?)))?
        .collect::<Result<_, _>>()?;
    for t in &tracks {
        tx.execute(
            "UPDATE track SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![t.0, if present { "ok" } else { "missing" }, now],
        )?;
    }
    tx.execute(
        "UPDATE file_op SET state = ?2 WHERE action_id = ?1",
        params![action.0, if undone { "reverted" } else { "done" }],
    )?;
    tx.execute(
        "UPDATE history_action SET undone_at = ?2 WHERE id = ?1",
        params![action.0, if undone { Some(now) } else { None }],
    )?;
    tx.commit()?;
    Ok(tracks)
}

/// Chave e argumentos da descrição de uma ação (para o aviso "Desfeito: …").
pub fn action_description(conn: &Connection, action: ActionId) -> Result<(String, Option<String>)> {
    Ok(conn.query_row(
        "SELECT description_key, description_args_json FROM history_action WHERE id = ?1",
        [action.0],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit,
        library::{ScannedTrack, ensure_source, upsert_scanned},
    };

    fn track(
        rel: &str,
        hash: &str,
        size: i64,
        fmt: &str,
        br: Option<u32>,
        artist: &str,
        title: &str,
    ) -> ScannedTrack {
        ScannedTrack {
            rel_path: rel.into(),
            quick_hash: hash.into(),
            file_size: size,
            mtime: 1,
            format: fmt.into(),
            bitrate: br,
            artist: Some(artist.into()),
            title: Some(title.into()),
            ..Default::default()
        }
    }

    fn seed() -> Connection {
        let mut conn = crate::open_in_memory().unwrap();
        let a = ensure_source(&conn, "/music", 0).unwrap();
        let b = ensure_source(&conn, "/downloads", 0).unwrap();
        let tx = conn.transaction().unwrap();
        upsert_scanned(
            &tx,
            a,
            &[
                track(
                    "house/losing.wav",
                    "h1",
                    100,
                    "wav",
                    None,
                    "Fisher",
                    "Losing It",
                ),
                track(
                    "copia/losing.wav",
                    "h1",
                    100,
                    "wav",
                    None,
                    "Fisher",
                    "Losing It",
                ),
                track("solo.mp3", "h9", 50, "mp3", Some(320), "Outro", "Solo"),
            ],
            1,
        )
        .unwrap();
        upsert_scanned(
            &tx,
            b,
            &[
                track(
                    "fisher-losing.mp3",
                    "h2",
                    10,
                    "mp3",
                    Some(320),
                    "FISHER",
                    "losing it!",
                ),
                // Mesmo tamanho e hash rápido, mas o conteúdo difere (colisão do hash rápido).
                track("falso.wav", "h1", 100, "wav", None, "Falso", "Positivo"),
            ],
            1,
        )
        .unwrap();
        tx.commit().unwrap();
        conn
    }

    fn no_fp(_: &[u32], _: &[u32]) -> f32 {
        0.0
    }

    /// "Lê" os arquivos: o conteúdo depende só do nome, e `falso.wav` difere dos outros.
    #[allow(clippy::unnecessary_wraps)]
    fn fake_hash(p: &Path) -> std::io::Result<String> {
        Ok(if p.ends_with("falso.wav") {
            "X".into()
        } else {
            "SAME".into()
        })
    }

    fn member(id: i64, format: &str, filled: u8) -> Member {
        Member {
            id: TrackId(id),
            rel_path: format!("{id}.{format}"),
            path: PathBuf::from(format!("/x/{id}.{format}")),
            source: "/x".into(),
            format: format.into(),
            bitrate: None,
            file_size: 10,
            rating: 0,
            genre: None,
            title: None,
            artist: None,
            filled,
            keep: false,
            created_at: id,
            file_hash: None,
            audio_hash: None,
            fingerprint: Vec::new(),
        }
    }

    /// Mede a busca de duplicatas numa biblioteca de 3 mil faixas (1 mil músicas × 3 cópias, cada
    /// uma com fingerprint de ~4 min). Rode com:
    /// `cargo test -p djpro-db --release bench_duplicatas -- --ignored --nocapture`
    #[test]
    #[ignore = "benchmark manual"]
    #[allow(clippy::print_stdout, clippy::cast_possible_truncation)]
    fn bench_duplicatas() {
        use std::time::Instant;
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/music", 0).unwrap();
        let songs = 1000_u32;
        let tx = conn.transaction().unwrap();
        let rows: Vec<ScannedTrack> = (0..songs * 3)
            .map(|i| {
                track(
                    &format!("s{}/c{}.wav", i / 3, i % 3),
                    &format!("h{i}"),
                    40_000_000 + i64::from(i),
                    "wav",
                    None,
                    &format!("Artista {}", i / 3),
                    &format!("Faixa {}", i / 3),
                )
            })
            .collect();
        upsert_scanned(&tx, src, &rows, 1).unwrap();
        tx.commit().unwrap();
        // Fingerprints pseudoaleatórias: as 3 cópias de uma música compartilham a mesma.
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM track ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for (n, id) in ids.iter().enumerate() {
            let song = (n / 3) as u32;
            let mut x = song.wrapping_mul(2_654_435_761).wrapping_add(1);
            let fp: Vec<u32> = (0..2000)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    x
                })
                .collect();
            crate::signature::save(
                &conn,
                TrackId(*id),
                "t",
                Some(&crate::signature::Computed {
                    audio_hash: format!("a{}", n % 3 + song as usize * 3 % 7),
                    fingerprint: fp,
                    duration_ms: 240_000,
                }),
                1,
            )
            .unwrap();
        }
        let t = Instant::now();
        let (groups, auto) = find_groups_and_auto(&conn, &|a, b| u8::from(a == b).into()).unwrap();
        println!(
            "3000 faixas: {} grupos na tela, {} automáticos, em {:?}",
            groups.len(),
            auto.len(),
            t.elapsed()
        );
    }

    #[test]
    fn same_audio_keeps_the_file_with_more_metadata_even_if_lower_quality() {
        // FLAC (lossless) sem tags × WAV com tags completas: o áudio é o mesmo.
        let wav_tagged = member(2, "wav", 7);
        let flac_bare = member(1, "flac", 1);
        let g = finish(
            Level::SameAudio,
            vec![flac_bare.clone(), wav_tagged.clone()],
        );
        assert_eq!(g.members.iter().find(|m| m.keep).unwrap().id, wav_tagged.id);
        // Na mesma música (gravações diferentes) a qualidade continua mandando.
        let mp3 = member(3, "mp3", 7);
        let g = finish(Level::SameSong, vec![mp3, flac_bare.clone()]);
        assert_eq!(g.members.iter().find(|m| m.keep).unwrap().id, flac_bare.id);
    }

    #[test]
    fn identical_confirmed_by_full_hash_and_version_by_metadata() {
        let conn = seed();
        assert_eq!(ensure_file_hashes(&conn, 5, &fake_hash).unwrap(), 3);
        let groups = find_groups(&conn, &no_fp).unwrap();

        let ident: Vec<_> = groups
            .iter()
            .filter(|g| g.level == Level::Identical)
            .collect();
        assert_eq!(ident.len(), 1, "o falso positivo do hash rápido não entra");
        assert_eq!(ident[0].members.len(), 2);
        assert_eq!(ident[0].recoverable_bytes, 100);

        // Fisher aparece com o MP3 de outra pasta (grafia diferente) como possível versão.
        let ver: Vec<_> = groups
            .iter()
            .filter(|g| g.level == Level::Version)
            .collect();
        assert_eq!(ver.len(), 1);
        assert_eq!(ver[0].members.len(), 3);
        // A regra mantém a de melhor qualidade (WAV) e sugere só uma.
        assert_eq!(ver[0].members.iter().filter(|m| m.keep).count(), 1);
        assert_eq!(
            ver[0].members.iter().find(|m| m.keep).unwrap().format,
            "wav"
        );
    }

    #[test]
    fn hashes_are_cached_until_the_file_changes() {
        let conn = seed();
        assert_eq!(ensure_file_hashes(&conn, 5, &fake_hash).unwrap(), 3);
        assert_eq!(ensure_file_hashes(&conn, 6, &fake_hash).unwrap(), 0);
        conn.execute(
            "UPDATE track SET mtime = 100 WHERE rel_path = 'falso.wav'",
            [],
        )
        .unwrap();
        assert_eq!(ensure_file_hashes(&conn, 7, &fake_hash).unwrap(), 1);
    }

    /// Fingerprint de mentira: o conteúdo é decidido pelo primeiro item.
    fn fp(tag: u32) -> Vec<u8> {
        encode_fp(&vec![tag << 16; 60])
    }

    fn sim(a: &[u32], b: &[u32]) -> f32 {
        if a[0] >> 16 == b[0] >> 16 { 1.0 } else { 0.0 }
    }

    fn set_sig(conn: &Connection, rel: &str, audio: &str, fingerprint: Option<&[u8]>) {
        conn.execute(
            "INSERT INTO track_signature (track_id, module_version, audio_hash, fingerprint, computed_at)
             SELECT id, 'x', ?2, ?3, 1 FROM track WHERE rel_path = ?1
             ON CONFLICT (track_id) DO UPDATE SET audio_hash = excluded.audio_hash,
                fingerprint = excluded.fingerprint",
            params![rel, audio, fingerprint],
        )
        .unwrap();
    }

    #[test]
    fn same_audio_and_same_song_levels_use_the_signature() {
        let conn = seed();
        ensure_file_hashes(&conn, 5, &fake_hash).unwrap();
        // WAV e MP3 de Fisher: áudio diferente, mas a mesma música (fingerprint igual).
        set_sig(&conn, "house/losing.wav", "A1", Some(&fp(7)));
        set_sig(&conn, "fisher-losing.mp3", "A2", Some(&fp(7)));
        // A cópia em outra pasta tem o mesmo áudio do WAV, mas bytes diferentes (tags).
        conn.execute("UPDATE track_signature SET file_hash = 'OUTRO' WHERE track_id = (SELECT id FROM track WHERE rel_path = 'copia/losing.wav')", []).unwrap();
        set_sig(&conn, "copia/losing.wav", "A1", Some(&fp(7)));
        // Música sem relação.
        set_sig(&conn, "solo.mp3", "B1", Some(&fp(9)));

        let groups = find_groups(&conn, &sim).unwrap();
        let level = |l: Level| groups.iter().filter(|g| g.level == l).collect::<Vec<_>>();

        // O mesmo áudio está dentro da mesma música: uma decisão só.
        assert!(level(Level::SameAudio).is_empty());

        let same_song = level(Level::SameSong);
        assert_eq!(same_song.len(), 1);
        assert_eq!(same_song[0].members.len(), 3, "WAV, cópia e MP3");
        // O mesmo artista/título já está coberto pelo grupo de mesma música.
        assert!(level(Level::Version).iter().all(|g| g.members.len() < 3));
        assert!(
            groups
                .iter()
                .all(|g| g.members.iter().all(|m| m.rel_path != "solo.mp3"))
        );

        // Sem fingerprints (análise incompleta), o nível "mesmo áudio" aparece sozinho.
        conn.execute("UPDATE track_signature SET fingerprint = NULL", [])
            .unwrap();
        let groups = find_groups(&conn, &sim).unwrap();
        let same_audio: Vec<_> = groups
            .iter()
            .filter(|g| g.level == Level::SameAudio)
            .collect();
        assert_eq!(same_audio.len(), 1);
        assert_eq!(same_audio[0].members.len(), 2);
    }

    #[test]
    fn ignored_group_disappears_and_returns_if_it_changes() {
        let conn = seed();
        ensure_file_hashes(&conn, 5, &fake_hash).unwrap();
        let key = find_groups(&conn, &no_fp)
            .unwrap()
            .into_iter()
            .find(|g| g.level == Level::Identical)
            .unwrap()
            .key;
        ignore(&conn, &key, 6).unwrap();
        assert!(
            find_groups(&conn, &no_fp)
                .unwrap()
                .iter()
                .all(|g| g.key != key)
        );
        unignore(&conn, &key).unwrap();
        assert!(
            find_groups(&conn, &no_fp)
                .unwrap()
                .iter()
                .any(|g| g.key == key)
        );
    }

    #[test]
    fn a_stale_hash_rewritten_with_the_real_one_leaves_the_identical_group() {
        let conn = seed();
        ensure_file_hashes(&conn, 5, &fake_hash).unwrap();
        let group = find_groups(&conn, &no_fp)
            .unwrap()
            .into_iter()
            .find(|g| g.level == Level::Identical)
            .unwrap();
        // O arquivo lido na resolução não bate com o hash guardado de uma das cópias.
        store_file_hash(&conn, group.members[1].id, "outro-conteudo", 9).unwrap();
        assert!(
            find_groups(&conn, &no_fp)
                .unwrap()
                .iter()
                .all(|g| g.level != Level::Identical || g.key != group.key),
            "o grupo desfeito não pode continuar preso"
        );
    }

    #[test]
    fn state_key_changes_only_when_the_search_input_changes() {
        let conn = seed();
        ensure_file_hashes(&conn, 5, &fake_hash).unwrap();
        let before = state_key(&conn).unwrap();
        assert_eq!(
            state_key(&conn).unwrap(),
            before,
            "sem mudança, mesma chave"
        );
        let key = find_groups(&conn, &no_fp).unwrap()[0].key.clone();
        ignore(&conn, &key, 6).unwrap();
        let ignored = state_key(&conn).unwrap();
        assert_ne!(ignored, before, "ignorar um grupo muda a chave");
        unignore(&conn, &key).unwrap();
        conn.execute(
            "UPDATE track SET updated_at = updated_at + 1 WHERE id = 1",
            [],
        )
        .unwrap();
        assert_ne!(
            state_key(&conn).unwrap(),
            before,
            "editar uma faixa muda a chave"
        );
    }

    #[test]
    fn review_clear_trashes_only_marked_tracks_and_is_undoable() {
        let mut conn = seed();
        assert_eq!(review_tracks(&conn).unwrap(), Vec::new());
        conn.execute("UPDATE track SET review = 1 WHERE id IN (1, 2)", [])
            .unwrap();
        let marked = review_tracks(&conn).unwrap();
        assert_eq!(marked.len(), 2);

        let action = record_trashed_as(
            &mut conn,
            &marked,
            &Origin::User,
            10,
            ("history-review-clear", r#"{"count":2}"#, "library"),
        )
        .unwrap()
        .unwrap();
        // Saem da lista (viram ausentes) e a ação guarda os dois caminhos.
        assert_eq!(review_tracks(&conn).unwrap(), Vec::new());
        assert_eq!(action_files(&conn, action).unwrap().len(), 2);
        assert_eq!(next_file_action(&conn, false).unwrap(), Some(action));

        // Desfazer traz as faixas de volta para Para revisar (a marca nunca foi tirada).
        set_files_state(&mut conn, action, true, true, 12).unwrap();
        assert_eq!(review_tracks(&conn).unwrap().len(), 2);

        // Sem nada marcado, não registra ação.
        assert!(
            record_trashed_as(&mut conn, &[], &Origin::User, 13, ("k", "{}", "library"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn trash_is_recorded_and_undoable_through_the_stack() {
        let mut conn = seed();
        ensure_file_hashes(&conn, 5, &fake_hash).unwrap();
        let g = find_groups(&conn, &no_fp)
            .unwrap()
            .into_iter()
            .find(|g| g.level == Level::Identical)
            .unwrap();
        let kept = g.members.iter().find(|m| m.keep).unwrap().id;
        let trashed: Vec<_> = g
            .members
            .iter()
            .filter(|m| !m.keep)
            .map(|m| (m.id, m.path.clone()))
            .collect();

        let action = record_trashed(&mut conn, kept, &trashed, &Origin::User, 10)
            .unwrap()
            .unwrap();
        assert!(
            find_groups(&conn, &no_fp)
                .unwrap()
                .iter()
                .all(|x| x.level != Level::Identical)
        );
        assert_eq!(action_files(&conn, action).unwrap().len(), 1);
        assert_eq!(action_files(&conn, action).unwrap()[0].op, "trash");

        // O desfazer comum recusa: só o app sabe restaurar da lixeira.
        assert_eq!(
            edit::next_kind(&conn, false).unwrap().as_deref(),
            Some("file_op")
        );
        assert!(edit::undo(&mut conn, 11).is_err());
        assert_eq!(next_file_action(&conn, false).unwrap(), Some(action));

        set_files_state(&mut conn, action, true, true, 12).unwrap();
        assert!(
            find_groups(&conn, &no_fp)
                .unwrap()
                .iter()
                .any(|x| x.level == Level::Identical)
        );
        assert_eq!(next_file_action(&conn, true).unwrap(), Some(action));
        assert!(next_file_action(&conn, false).unwrap().is_none());

        set_files_state(&mut conn, action, false, false, 13).unwrap();
        assert!(
            find_groups(&conn, &no_fp)
                .unwrap()
                .iter()
                .all(|x| x.level != Level::Identical)
        );
    }
}
