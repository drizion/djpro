//! Busca em disco para relocalizar faixas ausentes (spec §7.8).
//!
//! Camadas, da mais barata para a mais cara, sobre os arquivos de áudio das pastas indicadas:
//! 1. mesmo caminho relativo sob outra raiz;
//! 2. mesmo nome de arquivo e tamanho;
//! 3. `quick_hash` (só dos arquivos com o tamanho certo);
//! 4. `file_hash` (hash de todos os bytes, se a faixa já o tem);
//! 5. `audio_hash` (hash do áudio decodificado, spec §7.4): acha a faixa mesmo com tags, capa ou
//!    container diferentes. É a única camada que **decodifica** arquivos, então roda à parte
//!    ([`audio_search`] e [`match_audio`]) e só sobre o que as camadas baratas não resolveram.
//!
//! Todo candidato precisa ter o **tamanho** da faixa. Quando a faixa tem `quick_hash`, o arquivo
//! precisa bater nele: nome igual não basta. `audio_hash` e fingerprint (arquivo editado ou
//! convertido) entram quando a análise de assinatura estiver disponível para esse fluxo.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use djpro_core::{ids::TrackId, jobs::CancelToken};
use djpro_db::relocate::{MissingTrack, Revalidated, missing_tracks};
use rusqlite::Connection;
use walkdir::WalkDir;

use crate::{Result, full_hash, hash::quick_hash};
use djpro_core::model::AudioFormat;

/// Como o arquivo foi reconhecido; quanto maior, mais certeza.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchLevel {
    RelPath,
    NameSize,
    /// Mesmo áudio decodificado (arquivo retagueado, com outra capa ou em outro container).
    AudioHash,
    QuickHash,
    FileHash,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub track: TrackId,
    pub path: PathBuf,
    pub level: MatchLevel,
    /// 0.0 a 1.0.
    pub confidence: f32,
    /// Há outro arquivo igualmente bom: a UI/CLI deve pedir confirmação.
    pub ambiguous: bool,
}

impl Found {
    /// Pode ser aplicado sem perguntar: reconhecido por hash e sem concorrente.
    #[must_use]
    pub fn is_exact(&self) -> bool {
        !self.ambiguous && self.level >= MatchLevel::AudioHash
    }
}

struct File {
    path: PathBuf,
    size: i64,
    name: String,
    /// Caminho relativo à raiz em que foi achado, em minúsculas e com `/`.
    rel: String,
}

fn collect(roots: &[PathBuf], cancel: &CancelToken) -> Vec<File> {
    let mut out = Vec::new();
    for root in roots {
        for e in WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(std::result::Result::ok)
        {
            if cancel.is_canceled() {
                return out;
            }
            if !e.file_type().is_file()
                || e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .and_then(AudioFormat::from_extension)
                    .is_none()
            {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            let rel = e
                .path()
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/").to_lowercase())
                .unwrap_or_default();
            out.push(File {
                path: e.path().to_path_buf(),
                size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
                name: e.file_name().to_string_lossy().to_lowercase(),
                rel,
            });
        }
    }
    out
}

/// Procura candidatos para as faixas ausentes (`tracks = None`: todas) nas pastas `roots`.
///
/// # Errors
/// Erro de banco ao listar as faixas.
pub fn locate(
    conn: &Connection,
    tracks: Option<&[TrackId]>,
    roots: &[PathBuf],
    cancel: &CancelToken,
) -> Result<Vec<Found>> {
    let wanted = missing_tracks(conn, tracks)?;
    let files = collect(roots, cancel);
    let mut by_size: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, f) in files.iter().enumerate() {
        by_size.entry(f.size).or_default().push(i);
    }
    let mut quick_cache: HashMap<usize, Option<String>> = HashMap::new();
    let mut found = Vec::new();

    for t in &wanted {
        if cancel.is_canceled() {
            break;
        }
        if let Some(f) = best_for(t, &files, &by_size, &mut quick_cache) {
            found.push(f);
        }
    }
    Ok(found)
}

fn best_for(
    t: &MissingTrack,
    files: &[File],
    by_size: &HashMap<i64, Vec<usize>>,
    quick_cache: &mut HashMap<usize, Option<String>>,
) -> Option<Found> {
    let same_size = by_size.get(&t.file_size?)?;
    let rel = t.rel_path.replace('\\', "/").to_lowercase();
    let name = rel.rsplit('/').next().unwrap_or(&rel).to_owned();

    let mut hits: Vec<(MatchLevel, usize)> = Vec::new();
    for &i in same_size {
        let f = &files[i];
        let level = if let Some(want) = &t.quick_hash {
            // Com hash conhecido, o conteúdo decide.
            let got = quick_cache
                .entry(i)
                .or_insert_with(|| quick_hash(&f.path).ok())
                .as_deref();
            if got != Some(want.as_str()) {
                continue;
            }
            if let Some(full) = &t.file_hash
                && full_hash(&f.path).ok().as_deref() == Some(full.as_str())
            {
                MatchLevel::FileHash
            } else {
                MatchLevel::QuickHash
            }
        } else if f.rel == rel {
            MatchLevel::RelPath
        } else if f.name == name {
            MatchLevel::NameSize
        } else {
            continue;
        };
        hits.push((level, i));
    }
    let top = hits.iter().map(|(l, _)| *l).max()?;
    let best: Vec<usize> = hits
        .iter()
        .filter(|(l, _)| *l == top)
        .map(|(_, i)| *i)
        .collect();
    // Entre empates, prefere o que mantém o mesmo caminho relativo.
    let pick = best
        .iter()
        .copied()
        .find(|&i| files[i].rel == rel)
        .unwrap_or(best[0]);
    let confidence = match top {
        MatchLevel::FileHash => 1.0,
        MatchLevel::QuickHash => 0.97,
        MatchLevel::AudioHash => 0.95,
        MatchLevel::RelPath => 0.7,
        MatchLevel::NameSize => 0.5,
    };
    Some(Found {
        track: t.id,
        path: files[pick].path.clone(),
        level: top,
        confidence,
        // Vários arquivos distintos com o mesmo nível: quem decide é o usuário, a menos que um
        // deles seja o único com o mesmo caminho relativo.
        ambiguous: best.len() > 1 && files[pick].rel != rel,
    })
}

/// O que falta decodificar para a camada `audio_hash`: faixas ausentes ainda sem arquivo e os
/// arquivos de áudio das pastas que ainda não pertencem a nenhuma faixa presente.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AudioSearch {
    /// `(faixa, audio_hash)` das ausentes com assinatura calculada e sem arquivo achado.
    pub wanted: Vec<(TrackId, String)>,
    /// Arquivos a decodificar, **em ordem de caminho** (leitura sequencial, spec §13.5).
    pub files: Vec<PathBuf>,
}

impl AudioSearch {
    /// Nada a fazer: sem faixa que dependa do hash do áudio ou sem arquivo candidato.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.wanted.is_empty() || self.files.is_empty()
    }
}

/// Prepara a camada `audio_hash`: separa o que as camadas baratas (`already`, resultado de
/// [`locate`]) não resolveram. Não decodifica nada; quem decodifica é o chamador, que sabe o
/// tipo de disco e o hardware (leitor sequencial + workers, §13.5), e devolve o resultado para
/// [`match_audio`].
///
/// # Errors
/// Erro de banco.
pub fn audio_search(
    conn: &Connection,
    already: &[Found],
    roots: &[PathBuf],
    cancel: &CancelToken,
) -> Result<AudioSearch> {
    let done: std::collections::HashSet<TrackId> = already
        .iter()
        .filter(|f| f.is_exact())
        .map(|f| f.track)
        .collect();
    let wanted: Vec<(TrackId, String)> = missing_tracks(conn, None)?
        .into_iter()
        .filter(|m| !done.contains(&m.id))
        .filter_map(|m| m.audio_hash.map(|h| (m.id, h)))
        .collect();
    if wanted.is_empty() {
        return Ok(AudioSearch::default());
    }
    let present = djpro_db::relocate::present_paths(conn)?;
    let taken: std::collections::HashSet<&PathBuf> = already.iter().map(|f| &f.path).collect();
    let mut files: Vec<PathBuf> = collect(roots, cancel)
        .into_iter()
        .map(|f| f.path)
        .filter(|p| !taken.contains(p))
        .filter(|p| !present.contains(&p.to_string_lossy().replace('\\', "/").to_lowercase()))
        .collect();
    files.sort();
    files.dedup();
    Ok(AudioSearch { wanted, files })
}

/// Cruza o `audio_hash` das faixas ausentes com o dos arquivos decodificados (`hashed`:
/// `(arquivo, hash)`). Hash repetido (cópias do arquivo, ou duas faixas ausentes de mesmo áudio)
/// vira candidato `ambiguous`: quem decide é o usuário.
#[must_use]
pub fn match_audio(wanted: &[(TrackId, String)], hashed: &[(PathBuf, String)]) -> Vec<Found> {
    let mut by_hash: HashMap<&str, Vec<&PathBuf>> = HashMap::new();
    for (path, hash) in hashed {
        by_hash.entry(hash.as_str()).or_default().push(path);
    }
    let mut wants: HashMap<&str, usize> = HashMap::new();
    for (_, h) in wanted {
        *wants.entry(h.as_str()).or_default() += 1;
    }
    let mut out = Vec::new();
    for (track, hash) in wanted {
        let Some(files) = by_hash.get(hash.as_str()) else {
            continue;
        };
        let mut files = files.clone();
        files.sort();
        out.push(Found {
            track: *track,
            path: files[0].clone(),
            level: MatchLevel::AudioHash,
            confidence: 0.95,
            ambiguous: files.len() > 1 || wants[hash.as_str()] > 1,
        });
    }
    out
}

/// Religa sozinha os arquivos **movidos** dentro das pastas da biblioteca, logo após um
/// escaneamento: uma faixa ausente e uma faixa descoberta neste escaneamento (`id > after_id`) com o mesmo
/// tamanho e o mesmo `quick_hash`, um para um. O arquivo novo cede o lugar à faixa antiga, que
/// mantém nota, cues, histórico e análises. Só vale a correspondência única: com dois ausentes ou
/// dois novos iguais (cópias), nada é feito e a faixa fica em "Ausentes" para decisão do usuário.
/// Faixas antigas e idênticas nunca entram (uma cópia que já existia não é "o arquivo movido").
///
/// # Errors
/// Erro de banco.
pub fn auto_relocate(conn: &mut Connection, after_id: i64, now: i64) -> Result<usize> {
    let fresh = djpro_db::relocate::fresh_tracks(conn, after_id)?;
    if fresh.is_empty() {
        return Ok(0);
    }
    let missing = missing_tracks(conn, None)?;
    let key = |size: i64, hash: &str| (size, hash.to_owned());
    let mut gone: HashMap<(i64, String), Vec<TrackId>> = HashMap::new();
    for m in &missing {
        if let (Some(size), Some(hash)) = (m.file_size, &m.quick_hash) {
            gone.entry(key(size, hash)).or_default().push(m.id);
        }
    }
    let mut arrived: HashMap<(i64, String), Vec<&djpro_db::relocate::FreshTrack>> = HashMap::new();
    for f in &fresh {
        arrived
            .entry(key(f.file_size, &f.quick_hash))
            .or_default()
            .push(f);
    }
    let mut matches: Vec<(TrackId, PathBuf)> = Vec::new();
    for (k, ids) in &gone {
        if let (&[id], Some(&[f])) = (ids.as_slice(), arrived.get(k).map(Vec::as_slice)) {
            matches.push((id, f.path.clone()));
        }
    }
    if matches.is_empty() {
        return Ok(0);
    }
    matches.sort_by_key(|(id, _)| id.0);
    let (action, skipped) = djpro_db::relocate::relink_moved(conn, &matches, after_id, now)?;
    tracing::info!(
        religadas = matches.len() - skipped.len(),
        ignoradas = skipped.len(),
        ?action,
        "arquivos movidos religados"
    );
    Ok(matches.len() - skipped.len())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RemapReport {
    /// Arquivos que existem na raiz nova e são os mesmos.
    pub found: usize,
    /// Não existem na raiz nova.
    pub missing: usize,
    /// Existem, mas o conteúdo mudou (marcados "para revisar").
    pub mismatched: usize,
}

/// Verifica, sem alterar nada, o que acontece com cada faixa da fonte se a raiz virar
/// `new_root`: devolve a nova situação de cada uma para `djpro_db::relocate::remap_root`.
///
/// # Errors
/// Erro de banco.
pub fn revalidate(
    conn: &Connection,
    source_id: i64,
    new_root: &Path,
) -> Result<(Vec<Revalidated>, RemapReport)> {
    let mut stmt = conn.prepare(
        "SELECT id, rel_path, file_size, quick_hash FROM track
         WHERE source_id = ?1 AND status != 'corrupt' ORDER BY id",
    )?;
    let rows: Vec<(i64, String, Option<i64>, Option<String>)> = stmt
        .query_map([source_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let (mut out, mut rep) = (Vec::with_capacity(rows.len()), RemapReport::default());
    for (id, rel, size, hash) in rows {
        let abs = rel
            .split('/')
            .fold(new_root.to_path_buf(), |a, c| a.join(c));
        let status = match std::fs::metadata(&abs) {
            Err(_) => {
                rep.missing += 1;
                "missing"
            }
            Ok(m) => {
                let same_size = size.is_none_or(|s| i64::try_from(m.len()).ok() == Some(s));
                let same_hash = match &hash {
                    Some(h) => quick_hash(&abs).ok().as_deref() == Some(h.as_str()),
                    None => true,
                };
                if same_size && same_hash {
                    rep.found += 1;
                    "ok"
                } else {
                    rep.mismatched += 1;
                    "to_review"
                }
            }
        };
        out.push(Revalidated {
            track: TrackId(id),
            status,
        });
    }
    Ok((out, rep))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use djpro_db::library::{ScannedTrack, ensure_source, mark_missing, upsert_scanned};

    fn write(p: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    /// Biblioteca com 3 faixas ausentes cujos arquivos foram movidos para `new/`.
    fn setup(dir: &Path) -> (Connection, Vec<TrackId>) {
        let old = dir.join("old");
        let mut conn = djpro_db::open_in_memory().unwrap();
        let src = ensure_source(&conn, &old.to_string_lossy(), 0).unwrap();
        let content = [
            (b"AAAAAAAAAA".as_slice(), "a.wav"),
            (b"BBBBBBBBBBBB", "pack/b.wav"),
            (b"CCCCCCCC", "c.wav"),
        ];
        let mut scanned = Vec::new();
        for (bytes, rel) in content {
            write(&old.join(rel), bytes);
            scanned.push(ScannedTrack {
                rel_path: rel.into(),
                quick_hash: quick_hash(&old.join(rel)).unwrap(),
                file_size: i64::try_from(bytes.len()).unwrap(),
                format: "wav".into(),
                ..Default::default()
            });
        }
        let tx = conn.transaction().unwrap();
        upsert_scanned(&tx, src, &scanned, 0).unwrap();
        mark_missing(&tx, &[TrackId(1), TrackId(2), TrackId(3)], 1).unwrap();
        tx.commit().unwrap();
        (conn, vec![TrackId(1), TrackId(2), TrackId(3)])
    }

    #[test]
    fn finds_moved_and_renamed_files_by_content() {
        let dir = tempfile::tempdir().unwrap();
        let (conn, _) = setup(dir.path());
        let new = dir.path().join("new");
        // a.wav foi movido para outra pasta com outro nome; b.wav manteve a estrutura; c sumiu.
        write(&new.join("sets/renomeado.wav"), b"AAAAAAAAAA");
        write(&new.join("pack/b.wav"), b"BBBBBBBBBBBB");
        // Mesmo nome e tamanho de "c.wav", mas conteúdo diferente: não pode ser aceito.
        write(&new.join("c.wav"), b"XXXXXXXX");

        let found = locate(
            &conn,
            None,
            std::slice::from_ref(&new),
            &CancelToken::default(),
        )
        .unwrap();
        assert_eq!(
            found.len(),
            2,
            "o falso positivo com mesmo nome e tamanho não conta"
        );
        let a = found.iter().find(|f| f.track == TrackId(1)).unwrap();
        assert_eq!(a.path, new.join("sets/renomeado.wav"));
        assert_eq!(a.level, MatchLevel::QuickHash);
        assert!(a.is_exact());
        let b = found.iter().find(|f| f.track == TrackId(2)).unwrap();
        assert_eq!(b.path, new.join("pack/b.wav"));
    }

    #[test]
    fn name_and_size_fallback_when_there_is_no_hash_and_ambiguity_is_flagged() {
        let dir = tempfile::tempdir().unwrap();
        let (conn, _) = setup(dir.path());
        conn.execute("UPDATE track SET quick_hash = NULL", [])
            .unwrap();
        let new = dir.path().join("new");
        // Duas cópias do mesmo nome e tamanho em pastas diferentes: ambíguo.
        write(&new.join("x/a.wav"), b"AAAAAAAAAA");
        write(&new.join("y/a.wav"), b"AAAAAAAAAA");

        let found = locate(&conn, Some(&[TrackId(1)]), &[new], &CancelToken::default()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].level, MatchLevel::NameSize);
        assert!(found[0].ambiguous && !found[0].is_exact());
    }

    #[test]
    fn revalidate_classifies_each_track_under_the_new_root() {
        let dir = tempfile::tempdir().unwrap();
        let (conn, _) = setup(dir.path());
        let new = dir.path().join("hd");
        write(&new.join("a.wav"), b"AAAAAAAAAA"); // igual
        write(&new.join("pack/b.wav"), b"ZZZZZZZZZZZZ"); // mesmo tamanho, outro conteúdo
        // c.wav não existe

        let (reval, rep) = revalidate(&conn, 1, &new).unwrap();
        assert_eq!(
            rep,
            RemapReport {
                found: 1,
                missing: 1,
                mismatched: 1
            }
        );
        let status: Vec<_> = reval.iter().map(|r| r.status).collect();
        assert_eq!(status, ["ok", "to_review", "missing"]);
    }

    #[test]
    fn audio_hash_layer_finds_a_retagged_file_and_flags_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let (conn, _) = setup(dir.path());
        for (id, h) in [(1, "ha"), (2, "hb"), (3, "hc")] {
            conn.execute(
                "INSERT INTO track_signature (track_id, module_version, audio_hash, computed_at)
                 VALUES (?1, 'v', ?2, 0)",
                rusqlite::params![id, h],
            )
            .unwrap();
        }
        let new = dir.path().join("new");
        // Conteúdo diferente (outras tags): nenhuma camada barata acha.
        write(&new.join("a1.wav"), b"retagueado-a");
        write(&new.join("b1.wav"), b"retagueado-b");
        write(&new.join("b2.wav"), b"retagueado-b-copia");
        write(&new.join("z.wav"), b"outra-musica");
        let cancel = CancelToken::default();
        let cheap = locate(&conn, None, std::slice::from_ref(&new), &cancel).unwrap();
        assert_eq!(cheap, [] as [Found; 0]);

        let s = audio_search(&conn, &cheap, std::slice::from_ref(&new), &cancel).unwrap();
        assert_eq!(s.wanted.len(), 3);
        assert_eq!(s.files.len(), 4);
        assert!(s.files.windows(2).all(|w| w[0] < w[1]), "ordem de caminho");

        let hashed = vec![
            (new.join("a1.wav"), "ha".to_owned()),
            (new.join("b1.wav"), "hb".to_owned()),
            (new.join("b2.wav"), "hb".to_owned()),
            (new.join("z.wav"), "hz".to_owned()),
        ];
        let found = match_audio(&s.wanted, &hashed);
        assert_eq!(found.len(), 2, "hc não aparece em nenhum arquivo");
        let a = found.iter().find(|f| f.track == TrackId(1)).unwrap();
        assert_eq!(a.level, MatchLevel::AudioHash);
        assert!(a.is_exact());
        let b = found.iter().find(|f| f.track == TrackId(2)).unwrap();
        assert!(b.ambiguous && !b.is_exact(), "duas cópias do mesmo áudio");
    }

    #[test]
    fn audio_layer_skips_files_that_already_belong_to_present_tracks() {
        let dir = tempfile::tempdir().unwrap();
        let (conn, _) = setup(dir.path());
        conn.execute(
            "INSERT INTO track_signature (track_id, module_version, audio_hash, computed_at)
             VALUES (1, 'v', 'ha', 0)",
            [],
        )
        .unwrap();
        // Faixa 2 deixa de estar ausente: o arquivo dela não é candidato a mais nada.
        conn.execute("UPDATE track SET status = 'ok' WHERE id = 2", [])
            .unwrap();
        let old = dir.path().join("old");
        write(&old.join("a-novo.wav"), b"novo");
        let cancel = CancelToken::default();
        let s = audio_search(&conn, &[], std::slice::from_ref(&old), &cancel).unwrap();
        let names: Vec<_> = s
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"a-novo.wav".to_owned()));
        assert!(!names.contains(&"b.wav".to_owned()), "{names:?}");
    }
}
