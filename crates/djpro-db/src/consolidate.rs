//! Consolidar projeto (spec §7.9): juntar as músicas de todas as pastas da biblioteca (HD, SSD,
//! pendrive) num destino só. Aqui ficam o **planejamento** (para onde cada faixa vai, sem
//! sobrescrever nada) e o **registro** (uma ação do histórico que religa as faixas ao destino e
//! se desfaz). A cópia dos arquivos fica no app.
//!
//! O registro segue o modelo da relocalização (`relocate`): a faixa continua a mesma (nota,
//! gênero, cues, análises e histórico pertencem a ela) e só muda o endereço.
//!
//! | entidade | campo      | valores |
//! |----------|------------|---------|
//! | `track`  | `location` | `"<fonte>\|<caminho relativo>"` antes / depois |
//! | `config` | `excluded` | `0` / `1` da pasta que ficou sem faixas, antes / depois |

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::TrackId,
};
use rusqlite::{Connection, params};

use crate::{
    Result,
    edit::ActionSummary,
    history::{NewAction, record_in},
    library::ensure_source,
};

/// Como ficam as pastas dentro do destino.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    /// Uma subpasta por pasta de origem, mantendo a organização de cada uma (padrão).
    PerSource,
    /// Tudo direto na raiz do destino.
    Flat,
}

/// Uma faixa da biblioteca, com o que o planejamento precisa saber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: TrackId,
    pub source_id: i64,
    /// Raiz da pasta de origem (com `/`).
    pub root: String,
    pub rel_path: String,
    pub size: i64,
    pub quick_hash: Option<String>,
    /// A faixa está marcada como ausente (o arquivo não foi encontrado no último escaneamento).
    pub missing: bool,
    pub title: Option<String>,
    pub artist: Option<String>,
}

impl Entry {
    pub fn path(&self) -> PathBuf {
        Path::new(&self.root).join(&self.rel_path)
    }
}

/// Faixas das pastas ativas da biblioteca, em ordem de pasta e de caminho: é a ordem em que os
/// arquivos são lidos (leitura sequencial, spec §13.5).
pub fn entries(conn: &Connection) -> Result<Vec<Entry>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.source_id, s.root_path, t.rel_path, coalesce(t.file_size, 0), t.quick_hash,
                t.status = 'missing', t.title, t.artist
         FROM track t JOIN source s ON s.id = t.source_id
         WHERE s.excluded = 0
           AND NOT EXISTS (SELECT 1 FROM missing_dismissed d WHERE d.track_id = t.id)
         ORDER BY t.source_id, t.rel_path",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Entry {
                id: TrackId(r.get(0)?),
                source_id: r.get(1)?,
                root: r.get(2)?,
                rel_path: r.get(3)?,
                size: r.get(4)?,
                quick_hash: r.get(5)?,
                missing: r.get(6)?,
                title: r.get(7)?,
                artist: r.get(8)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// O que fazer com uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// Copiar o arquivo para o destino.
    Copy,
    /// O arquivo já está dentro do destino: só religa a faixa.
    AlreadyThere,
    /// Já existe no destino uma cópia idêntica (execução anterior interrompida): só religa.
    Reuse,
}

/// Uma faixa planejada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub id: TrackId,
    pub source_id: i64,
    pub src: PathBuf,
    /// Caminho relativo ao destino (com `/`).
    pub to_rel: String,
    pub size: i64,
    pub quick_hash: Option<String>,
    pub step: Step,
    /// O nome mudou porque já havia outro arquivo (ou outra faixa) com ele.
    pub renamed: bool,
}

/// O plano completo: o que mover e o que ficou de fora.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub items: Vec<Planned>,
    /// Faixas ausentes: não há arquivo para copiar. Ficam onde estão e aparecem na lista.
    pub missing: Vec<TrackId>,
}

/// Consultas ao destino que o planejamento precisa (feitas pelo app, no disco e no banco).
pub trait Destination {
    /// Já existe algo (arquivo no disco ou faixa no banco) neste caminho relativo?
    fn occupied(&self, rel: &str) -> bool;
    /// O que está nesse caminho é o mesmo arquivo da faixa? (tamanho e conteúdo iguais)
    fn is_same_file(&self, rel: &str, entry: &Entry) -> bool;
}

/// Caminho de `abs` relativo a `root`, se estiver dentro (sem diferenciar maiúsculas, como nos
/// sistemas de arquivos do Windows e do macOS).
pub fn relative_under(root: &str, abs: &Path) -> Option<String> {
    let p = abs.to_string_lossy().replace('\\', "/");
    let r = root.replace('\\', "/");
    let r = r.trim_end_matches('/');
    let rest = p
        .to_lowercase()
        .strip_prefix(&r.to_lowercase())?
        .strip_prefix('/')?
        .len();
    Some(p[p.len() - rest..].to_owned())
}

/// Nome da subpasta de uma origem: o último trecho do caminho (`D:/Musicas` → `Musicas`).
fn folder_name(root: &str) -> String {
    let name = root
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_end_matches(':');
    if name.is_empty() {
        "Musicas".into()
    } else {
        name.to_owned()
    }
}

/// Acrescenta ` (n)` ao nome do arquivo, antes da extensão.
fn with_suffix(rel: &str, n: u32) -> String {
    let (dir, file) = rel.rsplit_once('/').map_or(("", rel), |(d, f)| (d, f));
    let (stem, ext) = file
        .rsplit_once('.')
        .filter(|(s, _)| !s.is_empty())
        .map_or((file, ""), |(s, e)| (s, e));
    let name = if ext.is_empty() {
        format!("{stem} ({n})")
    } else {
        format!("{stem} ({n}).{ext}")
    };
    if dir.is_empty() {
        name
    } else {
        format!("{dir}/{name}")
    }
}

/// Planeja para onde cada faixa vai. Nunca escolhe um caminho já ocupado: se o nome repete, a
/// faixa ganha ` (2)`, ` (3)`... Faixas ausentes não entram nos itens. Isto não toca no disco.
pub fn plan(entries: &[Entry], dest_root: &str, layout: Layout, dest: &dyn Destination) -> Plan {
    // Subpasta de cada origem (nomes iguais viram `Musicas`, `Musicas (2)`).
    let mut folders: BTreeMap<i64, String> = BTreeMap::new();
    let mut used_folders: HashSet<String> = HashSet::new();
    for e in entries {
        if folders.contains_key(&e.source_id) {
            continue;
        }
        let base = folder_name(&e.root);
        let mut name = base.clone();
        let mut n = 1;
        while !used_folders.insert(name.to_lowercase()) {
            n += 1;
            name = format!("{base} ({n})");
        }
        folders.insert(e.source_id, name);
    }

    let mut taken: HashSet<String> = HashSet::new();
    let mut out = Plan::default();
    for e in entries {
        if e.missing {
            out.missing.push(e.id);
            continue;
        }
        let src = e.path();
        // Já está dentro do destino: não copia, só religa (mesmo caminho relativo ao destino).
        if let Some(rel) = relative_under(dest_root, &src) {
            taken.insert(rel.to_lowercase());
            out.items.push(Planned {
                id: e.id,
                source_id: e.source_id,
                src,
                to_rel: rel,
                size: e.size,
                quick_hash: e.quick_hash.clone(),
                step: Step::AlreadyThere,
                renamed: false,
            });
            continue;
        }
        out.items.push(Planned {
            id: e.id,
            source_id: e.source_id,
            src,
            to_rel: String::new(),
            size: e.size,
            quick_hash: e.quick_hash.clone(),
            step: Step::Copy,
            renamed: false,
        });
    }
    // Os que já estavam no destino reservaram seus nomes; agora os que serão copiados.
    for (item, e) in out
        .items
        .iter_mut()
        .zip(entries.iter().filter(|e| !e.missing))
    {
        if item.step != Step::Copy {
            continue;
        }
        let wanted = match layout {
            Layout::PerSource => format!("{}/{}", folders[&e.source_id], e.rel_path),
            Layout::Flat => e
                .rel_path
                .rsplit('/')
                .next()
                .unwrap_or(&e.rel_path)
                .to_owned(),
        };
        let mut candidate = wanted.clone();
        let mut n = 1;
        loop {
            let key = candidate.to_lowercase();
            if !taken.contains(&key) {
                if !dest.occupied(&candidate) {
                    item.step = Step::Copy;
                    break;
                }
                // Já há um arquivo igual: uma execução anterior interrompida. Reaproveita.
                if dest.is_same_file(&candidate, e) {
                    item.step = Step::Reuse;
                    break;
                }
            }
            n += 1;
            candidate = with_suffix(&wanted, n);
        }
        taken.insert(candidate.to_lowercase());
        item.renamed = candidate != wanted;
        item.to_rel = candidate;
    }
    out
}

/// Uma faixa que ficou no destino (copiada, reaproveitada ou que já estava lá).
#[derive(Debug, Clone)]
pub struct Moved {
    pub id: TrackId,
    pub from_source: i64,
    pub from_rel: String,
    pub to_rel: String,
    /// Arquivo criado por cópia (vai para o diário `file_op`). `None` se não houve cópia.
    pub copy: Option<(PathBuf, PathBuf)>,
    pub quick_hash: Option<String>,
}

/// Faixas que já estão registradas no destino (se ele já é uma pasta da biblioteca): os
/// caminhos relativos, em minúsculas, que um nome novo não pode ocupar.
pub fn taken_at(conn: &Connection, dest_root: &str) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare(
        "SELECT lower(t.rel_path) FROM track t JOIN source s ON s.id = t.source_id
         WHERE s.root_path = ?1",
    )?;
    let rows = stmt
        .query_map([dest_root], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Situação de uma pasta depois de desfazer ou refazer uma consolidação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceState {
    pub root: String,
    /// Está no fluxo de trabalho (não foi tirada)?
    pub active: bool,
    pub tracks: i64,
}

/// As pastas que uma consolidação mexeu (origens e destino), com a situação atual. Serve para
/// acertar a configuração da área (`.djpro`) depois de desfazer/refazer, que só mexem no banco.
pub fn touched_sources(conn: &Connection, action: i64) -> Result<Vec<SourceState>> {
    let mut stmt = conn.prepare(
        "SELECT s.root_path, s.excluded = 0, (SELECT count(*) FROM track WHERE source_id = s.id)
         FROM source s WHERE s.id IN (
             SELECT CAST(substr(v, 1, instr(v, '|') - 1) AS INTEGER) FROM (
                 SELECT old_value AS v FROM change_log WHERE action_id = ?1 AND field = 'location'
                 UNION SELECT new_value FROM change_log WHERE action_id = ?1 AND field = 'location'))
         ORDER BY s.id",
    )?;
    let rows = stmt
        .query_map([action], |r| {
            Ok(SourceState {
                root: r.get(0)?,
                active: r.get(1)?,
                tracks: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Registra a consolidação: religa cada faixa ao destino e tira do fluxo as pastas que ficaram
/// sem faixas, tudo numa ação (`config`) do histórico. Desfazer volta cada faixa ao caminho
/// anterior; as cópias no destino ficam (o DJPro nunca apaga arquivo por desfazer isto).
/// `None` se nada foi movido; senão, a ação e as raízes das pastas que saíram do fluxo.
pub fn record(
    conn: &mut Connection,
    dest_root: &str,
    moved: &[Moved],
    origin: &Origin,
    now: i64,
) -> Result<Option<(ActionSummary, Vec<String>)>> {
    if moved.is_empty() {
        return Ok(None);
    }
    let mut emptied: Vec<String> = Vec::new();
    let tx = conn.transaction()?;
    let dest = ensure_source(&tx, dest_root, now)?;
    let mut changes = Vec::new();
    let mut sources_touched: Vec<i64> = Vec::new();
    for m in moved {
        tx.execute(
            "UPDATE track SET source_id = ?2, rel_path = ?3, updated_at = ?4 WHERE id = ?1",
            params![m.id.0, dest, m.to_rel, now],
        )?;
        changes.push(Change {
            entity: Entity::Track,
            entity_id: m.id.0,
            field: "location".into(),
            old_value: Some(format!("{}|{}", m.from_source, m.from_rel)),
            new_value: Some(format!("{dest}|{}", m.to_rel)),
        });
        if m.from_source != dest && !sources_touched.contains(&m.from_source) {
            sources_touched.push(m.from_source);
        }
    }
    // Pasta de origem sem nenhuma faixa: sai do fluxo (senão o próximo escaneamento traria os
    // originais de volta como faixas novas). As que ainda têm faixas (ausentes, falhas) ficam.
    for s in sources_touched {
        let left: i64 = tx.query_row(
            "SELECT count(*) FROM track WHERE source_id = ?1",
            [s],
            |r| r.get(0),
        )?;
        if left == 0 {
            emptied.push(
                tx.query_row("SELECT root_path FROM source WHERE id = ?1", [s], |r| {
                    r.get(0)
                })?,
            );
            tx.execute("UPDATE source SET excluded = 1 WHERE id = ?1", [s])?;
            changes.push(Change {
                entity: Entity::Config,
                entity_id: s,
                field: "excluded".into(),
                old_value: Some("0".into()),
                new_value: Some("1".into()),
            });
        }
    }
    let tracks: Vec<TrackId> = moved.iter().map(|m| m.id).collect();
    let args = serde_json::json!({ "count": tracks.len(), "destination": dest_root }).to_string();
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Config,
            origin,
            description_key: "history-consolidate",
            description_args_json: Some(&args),
            screen: Some("consolidate"),
            at_unix: now,
        },
        &changes,
    )?;
    {
        let mut ins = tx.prepare(
            "INSERT INTO file_op (action_id, op, src_path, dst_path, content_hash, state, at)
             VALUES (?1, 'copy', ?2, ?3, ?4, 'done', ?5)",
        )?;
        for m in moved {
            if let Some((src, dst)) = &m.copy {
                ins.execute(params![
                    action.0,
                    src.to_string_lossy(),
                    dst.to_string_lossy(),
                    m.quick_hash,
                    now
                ])?;
            }
        }
    }
    tx.commit()?;
    Ok(Some((
        ActionSummary {
            id: action,
            description_key: "history-consolidate".into(),
            args_json: Some(args),
            tracks,
        },
        emptied,
    )))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit,
        library::{ScannedTrack, upsert_scanned},
        query::tracks_by_ids,
    };

    struct Dest {
        files: HashSet<String>,
        same: HashSet<String>,
    }
    impl Destination for Dest {
        fn occupied(&self, rel: &str) -> bool {
            self.files.contains(&rel.to_lowercase())
        }
        fn is_same_file(&self, rel: &str, _: &Entry) -> bool {
            self.same.contains(&rel.to_lowercase())
        }
    }
    fn empty() -> Dest {
        Dest {
            files: HashSet::new(),
            same: HashSet::new(),
        }
    }

    fn entry(id: i64, source: i64, root: &str, rel: &str) -> Entry {
        Entry {
            id: TrackId(id),
            source_id: source,
            root: root.into(),
            rel_path: rel.into(),
            size: 10,
            quick_hash: Some(format!("h{id}")),
            missing: false,
            title: None,
            artist: None,
        }
    }

    #[test]
    fn per_source_keeps_structure_and_separates_same_named_folders() {
        let list = [
            entry(1, 1, "D:/Musicas", "House/a.mp3"),
            entry(2, 2, "E:/Musicas", "House/a.mp3"),
            entry(3, 3, "F:/Pendrive", "b.wav"),
        ];
        let p = plan(&list, "G:/Projeto", Layout::PerSource, &empty());
        let rels: Vec<_> = p.items.iter().map(|i| i.to_rel.as_str()).collect();
        assert_eq!(
            rels,
            [
                "Musicas/House/a.mp3",
                "Musicas (2)/House/a.mp3",
                "Pendrive/b.wav"
            ]
        );
        assert!(p.items.iter().all(|i| !i.renamed && i.step == Step::Copy));
    }

    #[test]
    fn flat_never_overwrites_repeated_names() {
        let list = [
            entry(1, 1, "D:/M", "a/x.mp3"),
            entry(2, 1, "D:/M", "b/x.mp3"),
            entry(3, 2, "E:/M", "X.MP3"),
        ];
        let mut dest = empty();
        dest.files.insert("x (2).mp3".into());
        let p = plan(&list, "G:/P", Layout::Flat, &dest);
        let rels: Vec<_> = p.items.iter().map(|i| i.to_rel.as_str()).collect();
        // `x (2).mp3` já existe no disco, então o segundo vira `(3)`; o terceiro, `(4)`.
        assert_eq!(rels, ["x.mp3", "x (3).mp3", "X (4).MP3"]);
        assert!(p.items[1].renamed && p.items[2].renamed);
    }

    #[test]
    fn missing_tracks_are_listed_not_planned() {
        let mut gone = entry(2, 1, "D:/M", "b.mp3");
        gone.missing = true;
        let p = plan(
            &[entry(1, 1, "D:/M", "a.mp3"), gone],
            "G:/P",
            Layout::PerSource,
            &empty(),
        );
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.missing, [TrackId(2)]);
    }

    #[test]
    fn files_already_inside_the_destination_are_not_copied() {
        let p = plan(
            &[entry(1, 1, "G:/Projeto/Antigas", "a.mp3")],
            "g:/projeto",
            Layout::PerSource,
            &empty(),
        );
        assert_eq!(p.items[0].step, Step::AlreadyThere);
        assert_eq!(p.items[0].to_rel, "Antigas/a.mp3");
    }

    #[test]
    fn an_identical_copy_from_an_interrupted_run_is_reused() {
        let mut dest = empty();
        dest.files.insert("m/a.mp3".into());
        dest.same.insert("m/a.mp3".into());
        let p = plan(
            &[entry(1, 1, "D:/M", "a.mp3")],
            "G:/P",
            Layout::PerSource,
            &dest,
        );
        assert_eq!(p.items[0].step, Step::Reuse);
        assert_eq!(p.items[0].to_rel, "M/a.mp3");
        assert!(!p.items[0].renamed);
    }

    #[test]
    fn suffix_goes_before_the_extension() {
        assert_eq!(with_suffix("a/b.mp3", 2), "a/b (2).mp3");
        assert_eq!(with_suffix("semext", 3), "semext (3)");
        assert_eq!(with_suffix(".oculto", 2), ".oculto (2)");
    }

    fn seed() -> (Connection, Vec<TrackId>) {
        let mut conn = crate::open_in_memory().unwrap();
        let hd = ensure_source(&conn, "/hd/Musicas", 0).unwrap();
        let usb = ensure_source(&conn, "/usb/Sets", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |rel: &str| ScannedTrack {
            rel_path: rel.into(),
            quick_hash: rel.into(),
            format: "mp3".into(),
            title: Some(rel.into()),
            ..ScannedTrack::default()
        };
        upsert_scanned(&tx, hd, &[mk("a.mp3")], 1).unwrap();
        upsert_scanned(&tx, usb, &[mk("b.mp3")], 1).unwrap();
        tx.commit().unwrap();
        let ids = entries(&conn).unwrap().iter().map(|e| e.id).collect();
        (conn, ids)
    }

    #[test]
    fn record_relinks_excludes_emptied_sources_and_undo_restores_everything() {
        let (mut conn, ids) = seed();
        let (a, b) = (ids[0], ids[1]);
        let rows = entries(&conn).unwrap();
        assert_eq!(rows.len(), 2);
        let moved: Vec<Moved> = rows
            .iter()
            .map(|e| Moved {
                id: e.id,
                from_source: e.source_id,
                from_rel: e.rel_path.clone(),
                to_rel: format!("Pasta/{}", e.rel_path),
                copy: Some((
                    e.path(),
                    PathBuf::from(format!("/dest/Pasta/{}", e.rel_path)),
                )),
                quick_hash: e.quick_hash.clone(),
            })
            .collect();
        let (action, emptied) = record(&mut conn, "/dest", &moved, &Origin::User, 5)
            .unwrap()
            .unwrap();
        assert_eq!(emptied, ["/hd/Musicas", "/usb/Sets"]);
        assert_eq!(action.description_key, "history-consolidate");

        let now = entries(&conn).unwrap();
        assert!(now.iter().all(|e| e.root == "/dest"));
        assert_eq!(now[0].rel_path, "Pasta/a.mp3");
        let excluded: i64 = conn
            .query_row("SELECT count(*) FROM source WHERE excluded = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(excluded, 2);
        let ops: i64 = conn
            .query_row(
                "SELECT count(*) FROM file_op WHERE op = 'copy' AND state = 'done'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ops, 2);

        // Desfazer: cada faixa volta ao caminho anterior e as pastas voltam ao fluxo.
        let undone = edit::undo(&mut conn, 6).unwrap().unwrap();
        let st = touched_sources(&conn, undone.id.0).unwrap();
        let by_root = |r: &str| st.iter().find(|s| s.root == r).unwrap().clone();
        assert_eq!(
            (by_root("/hd/Musicas").active, by_root("/hd/Musicas").tracks),
            (true, 1)
        );
        assert_eq!(
            (by_root("/dest").active, by_root("/dest").tracks),
            (true, 0)
        );
        let back = tracks_by_ids(&conn, &[a, b]).unwrap();
        assert_eq!(back.iter().find(|r| r.id == a).unwrap().rel_path, "a.mp3");
        let roots: Vec<String> = entries(&conn)
            .unwrap()
            .into_iter()
            .map(|e| e.root)
            .collect();
        assert_eq!(roots, ["/hd/Musicas", "/usb/Sets"]);

        // Refazer reaplica.
        edit::redo(&mut conn, 7).unwrap().unwrap();
        assert!(entries(&conn).unwrap().iter().all(|e| e.root == "/dest"));
    }

    #[test]
    fn a_source_that_still_has_tracks_stays_active() {
        let (mut conn, ids) = seed();
        let rows = entries(&conn).unwrap();
        // Só a faixa do HD é movida; a do pendrive (ausente, por exemplo) fica.
        let e = rows.iter().find(|e| e.id == ids[0]).unwrap();
        let moved = [Moved {
            id: e.id,
            from_source: e.source_id,
            from_rel: e.rel_path.clone(),
            to_rel: "M/a.mp3".into(),
            copy: None,
            quick_hash: None,
        }];
        record(&mut conn, "/dest", &moved, &Origin::User, 5).unwrap();
        let active: Vec<String> = entries(&conn)
            .unwrap()
            .into_iter()
            .map(|e| e.root)
            .collect();
        assert_eq!(active, ["/usb/Sets", "/dest"]);
    }
}
