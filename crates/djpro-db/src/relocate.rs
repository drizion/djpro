//! Relocalização de arquivos (spec §7.8): religar faixas ausentes ao arquivo novo e trocar a raiz
//! de uma fonte. A busca em disco fica em `djpro-scan`; aqui ficam os dados e o registro.
//!
//! O caminho é só o "endereço atual" da faixa: religar muda onde ela está **sem perder** nota,
//! gênero, cues, histórico ou análises, que pertencem à faixa. Cada religação é uma ação do
//! histórico (tipo `config`) e entra na pilha do Ctrl+Z.
//!
//! | entidade | campo       | valores |
//! |----------|-------------|---------|
//! | `track`  | `location`  | `"<fonte>\|<caminho relativo>"` antes / depois |
//! | `track`  | `missing_dismissed` | `1` dispensada / `0` cobrada, antes / depois |
//! | `track`  | `status`    | `ok`, `missing`, `to_review` antes / depois (troca de raiz) |
//! | `source` | `root_path` | raiz antes / depois |

use std::path::{Path, PathBuf};

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::TrackId,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::{
    Error, Result,
    edit::ActionSummary,
    history::{NewAction, record_in},
};

/// Faixa ausente, com o que identifica o arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingTrack {
    pub id: TrackId,
    pub source_id: i64,
    pub rel_path: String,
    pub file_size: Option<i64>,
    pub quick_hash: Option<String>,
    /// Hash de todos os bytes, se já foi calculado (duplicatas).
    pub file_hash: Option<String>,
    /// Hash do áudio decodificado (assinatura, §7.4): reconhece a faixa mesmo com tags, capa ou
    /// container diferentes.
    pub audio_hash: Option<String>,
}

/// Faixas ausentes (`ids = None`: todas).
pub fn missing_tracks(conn: &Connection, ids: Option<&[TrackId]>) -> Result<Vec<MissingTrack>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.source_id, t.rel_path, t.file_size, t.quick_hash, g.file_hash, g.audio_hash
         FROM track t LEFT JOIN track_signature g ON g.track_id = t.id
         WHERE t.status = 'missing' AND t.source_id IS NOT NULL AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY t.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(MissingTrack {
            id: TrackId(r.get(0)?),
            source_id: r.get(1)?,
            rel_path: r.get(2)?,
            file_size: r.get(3)?,
            quick_hash: r.get(4)?,
            file_hash: r.get(5)?,
            audio_hash: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        if ids.is_none_or(|ids| ids.contains(&row.id)) {
            out.push(row);
        }
    }
    Ok(out)
}

/// Caminhos (minúsculos, com `/`) de todas as faixas que **não** estão ausentes: esses arquivos
/// já pertencem à biblioteca e não são candidatos a "arquivo da faixa ausente".
pub fn present_paths(conn: &Connection) -> Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare(
        "SELECT s.root_path, t.rel_path FROM track t JOIN source s ON s.id = t.source_id
         WHERE t.status != 'missing'",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = std::collections::HashSet::new();
    for row in rows {
        let (root, rel) = row?;
        out.insert(norm(&format!(
            "{}/{}",
            root.trim_end_matches(['/', '\\']),
            rel
        )));
    }
    Ok(out)
}

/// Raízes das fontes: `(id, caminho)`.
pub fn source_roots(conn: &Connection) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare("SELECT id, root_path FROM source ORDER BY id")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Uma pasta da área de trabalho, para a tela "Reconectar pastas" (spec §5.3).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SourceOverview {
    pub id: i64,
    pub root: String,
    /// Faixas da fonte (todas as situações).
    pub tracks: i64,
    /// Delas, ausentes.
    pub missing: i64,
}

/// As pastas da área de trabalho (sem as excluídas), com quantas faixas têm e quantas faltam.
pub fn source_overview(conn: &Connection) -> Result<Vec<SourceOverview>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.root_path, count(t.id), coalesce(sum(t.status = 'missing'), 0)
         FROM source s LEFT JOIN track t ON t.source_id = s.id
         WHERE s.excluded = 0
         GROUP BY s.id ORDER BY s.id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(SourceOverview {
                id: r.get(0)?,
                root: r.get(1)?,
                tracks: r.get(2)?,
                missing: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn norm(p: &str) -> String {
    p.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// A fonte cuja raiz contém `path`, e o caminho relativo (com `/`). A raiz mais específica vence.
fn locate_in_sources(roots: &[(i64, String)], path: &Path) -> Option<(i64, String)> {
    let p = path.to_string_lossy().replace('\\', "/");
    let lower = p.to_lowercase();
    roots
        .iter()
        .filter_map(|(id, root)| {
            let r = norm(root);
            let rest = lower.strip_prefix(&r)?.strip_prefix('/')?;
            // O caminho relativo mantém a caixa original do arquivo.
            Some((*id, p[p.len() - rest.len()..].to_owned(), r.len()))
        })
        .max_by_key(|(_, _, len)| *len)
        .map(|(id, rel, _)| (id, rel))
}

/// A fonte que contém `path` (e o caminho relativo), se o arquivo está dentro da biblioteca.
pub fn source_of(conn: &Connection, path: &Path) -> Result<Option<(i64, String)>> {
    Ok(locate_in_sources(&source_roots(conn)?, path))
}

/// Motivo de uma religação não aplicada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skipped {
    /// O arquivo não está dentro de nenhuma pasta da área de trabalho.
    OutsideSources,
    /// Já existe outra faixa com dados do usuário nesse endereço.
    Occupied,
    /// A faixa não está ausente (ou não existe).
    NotMissing,
}

/// Uma faixa "limpa": só dados de escaneamento, sem nota, edição, cue nem histórico.
///
/// `ignore_rating`: a nota que veio da tag do arquivo (faixa recém-descoberta) não conta como
/// dado do usuário.
fn pristine(tx: &Transaction<'_>, id: i64, ignore_rating: bool) -> Result<bool> {
    let dirty: (i64, i64) =
        tx.query_row("SELECT dirty, rating FROM track WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    let used: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM change_log WHERE entity = 'track' AND entity_id = ?1)
            OR EXISTS(SELECT 1 FROM track_recording tr JOIN cue c ON c.recording_id = tr.recording_id
                      WHERE tr.track_id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    Ok(dirty.0 == 0 && (ignore_rating || dirty.1 == 0) && !used)
}

/// Resultado de [`relink`]: a ação (se algo foi religado) e o que ficou de fora.
pub type RelinkOutcome = (Option<ActionSummary>, Vec<(TrackId, Skipped)>);

/// Religa cada faixa ao arquivo indicado, numa única ação. Se já existe uma faixa "limpa" (só
/// dados de escaneamento) no endereço novo, ela é removida: seus dados vêm do arquivo e voltam no
/// próximo escaneamento se o desfazer for usado. Devolve a ação e o que ficou de fora.
pub fn relink(
    conn: &mut Connection,
    matches: &[(TrackId, PathBuf)],
    origin: &Origin,
    now: i64,
) -> Result<RelinkOutcome> {
    relink_inner(conn, matches, origin, now, None, "history-relink")
}

/// Religação automática de arquivos movidos, logo após um escaneamento: o arquivo novo
/// (`id > after_id`) ainda é só dado de escaneamento e cede o lugar à faixa antiga.
pub fn relink_moved(
    conn: &mut Connection,
    matches: &[(TrackId, PathBuf)],
    after_id: i64,
    now: i64,
) -> Result<RelinkOutcome> {
    relink_inner(
        conn,
        matches,
        &Origin::External,
        now,
        Some(after_id),
        "history-relink-auto",
    )
}

fn relink_inner(
    conn: &mut Connection,
    matches: &[(TrackId, PathBuf)],
    origin: &Origin,
    now: i64,
    fresh_after: Option<i64>,
    description_key: &'static str,
) -> Result<RelinkOutcome> {
    let roots = source_roots(conn)?;
    let tx = conn.transaction()?;
    let (mut changes, mut done, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for (id, path) in matches {
        let current: Option<(i64, String, String)> = tx
            .query_row(
                "SELECT source_id, rel_path, status FROM track WHERE id = ?1",
                [id.0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((old_source, old_rel, status)) = current.filter(|(_, _, s)| s == "missing") else {
            skipped.push((*id, Skipped::NotMissing));
            continue;
        };
        let _ = status;
        let Some((source, rel)) = locate_in_sources(&roots, path) else {
            skipped.push((*id, Skipped::OutsideSources));
            continue;
        };
        let occupant: Option<i64> = tx
            .query_row(
                "SELECT id FROM track WHERE source_id = ?1 AND rel_path = ?2 COLLATE NOCASE AND id != ?3",
                params![source, rel, id.0],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(other) = occupant {
            let fresh = fresh_after.is_some_and(|after| other > after);
            if pristine(&tx, other, fresh)? {
                tx.execute("DELETE FROM track WHERE id = ?1", [other])?;
            } else {
                skipped.push((*id, Skipped::Occupied));
                continue;
            }
        }
        let (size, mtime) = std::fs::metadata(path).map_or((None, None), |m| {
            let secs = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|d| i64::try_from(d.as_secs()).ok());
            (i64::try_from(m.len()).ok(), secs)
        });
        tx.execute(
            "UPDATE track SET source_id = ?2, rel_path = ?3, status = 'ok',
                file_size = coalesce(?4, file_size), mtime = coalesce(?5, mtime), updated_at = ?6
             WHERE id = ?1",
            params![id.0, source, rel, size, mtime, now],
        )?;
        changes.push(Change {
            entity: Entity::Track,
            entity_id: id.0,
            field: "location".into(),
            old_value: Some(format!("{old_source}|{old_rel}")),
            new_value: Some(format!("{source}|{rel}")),
        });
        changes.push(Change {
            entity: Entity::Track,
            entity_id: id.0,
            field: "status".into(),
            old_value: Some("missing".into()),
            new_value: Some("ok".into()),
        });
        done.push(*id);
    }
    if done.is_empty() {
        return Ok((None, skipped));
    }
    let args = format!(r#"{{"count":{}}}"#, done.len());
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Config,
            origin,
            description_key,
            description_args_json: Some(&args),
            screen: Some("relocate"),
            at_unix: now,
        },
        &changes,
    )?;
    tx.commit()?;
    Ok((
        Some(ActionSummary {
            id: action,
            description_key: description_key.into(),
            args_json: Some(args),
            tracks: done,
        }),
        skipped,
    ))
}

/// Faixa descoberta no último escaneamento, candidata a ser um arquivo ausente que foi movido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshTrack {
    pub id: TrackId,
    pub path: PathBuf,
    pub file_size: i64,
    pub quick_hash: String,
}

/// Maior id de faixa: marca o que já existia antes de um escaneamento.
pub fn last_track_id(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT coalesce(max(id), 0) FROM track", [], |r| r.get(0))?)
}

/// Faixas `ok` criadas depois de `after_id` (ids novos), com o caminho completo.
pub fn fresh_tracks(conn: &Connection, after_id: i64) -> Result<Vec<FreshTrack>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, s.root_path, t.rel_path, t.file_size, t.quick_hash
         FROM track t JOIN source s ON s.id = t.source_id
         WHERE t.status = 'ok' AND t.id > ?1 AND t.quick_hash IS NOT NULL
           AND t.file_size IS NOT NULL AND s.excluded = 0",
    )?;
    let rows = stmt.query_map([after_id], |r| {
        let root: String = r.get(1)?;
        let rel: String = r.get(2)?;
        Ok(FreshTrack {
            id: TrackId(r.get(0)?),
            path: Path::new(&root).join(rel),
            file_size: r.get(3)?,
            quick_hash: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Campo do histórico de "dispensar ausentes" (entidade `track`): `"1"` dispensada, vazio não.
pub const DISMISS_FIELD: &str = "missing_dismissed";

/// Dispensa (ou, com `dismissed = false`, volta a cobrar) faixas ausentes da lista "Ausentes".
/// Só mexe em faixas `missing`. Uma ação do histórico; `None` se nada mudou.
pub fn set_dismissed(
    conn: &mut Connection,
    ids: &[TrackId],
    dismissed: bool,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let tx = conn.transaction()?;
    let (mut changes, mut done) = (Vec::new(), Vec::new());
    for id in ids {
        let missing: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM track WHERE id = ?1 AND status = 'missing')",
            [id.0],
            |r| r.get(0),
        )?;
        if !missing {
            continue;
        }
        let rows = if dismissed {
            tx.execute(
                "INSERT OR IGNORE INTO missing_dismissed (track_id, at) VALUES (?1, ?2)",
                params![id.0, now],
            )?
        } else {
            tx.execute("DELETE FROM missing_dismissed WHERE track_id = ?1", [id.0])?
        };
        if rows == 0 {
            continue;
        }
        let (old, new) = if dismissed { ("0", "1") } else { ("1", "0") };
        changes.push(Change {
            entity: Entity::Track,
            entity_id: id.0,
            field: DISMISS_FIELD.into(),
            old_value: Some(old.into()),
            new_value: Some(new.into()),
        });
        done.push(*id);
    }
    if done.is_empty() {
        return Ok(None);
    }
    let args = format!(r#"{{"count":{}}}"#, done.len());
    let key = if dismissed {
        "history-missing-dismiss"
    } else {
        "history-missing-restore"
    };
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Config,
            origin,
            description_key: key,
            description_args_json: Some(&args),
            screen: Some("library"),
            at_unix: now,
        },
        &changes,
    )?;
    tx.commit()?;
    Ok(Some(ActionSummary {
        id: action,
        description_key: key.into(),
        args_json: Some(args),
        tracks: done,
    }))
}

/// Nova situação de uma faixa depois de trocar a raiz da fonte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Revalidated {
    pub track: TrackId,
    /// `ok`, `missing` ou `to_review` (o arquivo existe mas não é o mesmo).
    pub status: &'static str,
}

/// Troca a raiz da fonte e aplica as situações revalidadas pela busca em disco, numa ação.
pub fn remap_root(
    conn: &mut Connection,
    source_id: i64,
    new_root: &str,
    revalidated: &[Revalidated],
    origin: &Origin,
    now: i64,
) -> Result<ActionSummary> {
    let tx = conn.transaction()?;
    let old: String = tx
        .query_row(
            "SELECT root_path FROM source WHERE id = ?1",
            [source_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(Error::Invalid {
            field: "source",
            value: source_id.to_string(),
        })?;
    let clash: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM source WHERE root_path = ?1 AND id != ?2)",
        params![new_root, source_id],
        |r| r.get(0),
    )?;
    if clash {
        return Err(Error::Invalid {
            field: "root_path",
            value: new_root.to_owned(),
        });
    }
    tx.execute(
        "UPDATE source SET root_path = ?1, last_seen_at = ?2 WHERE id = ?3",
        params![new_root, now, source_id],
    )?;
    let mut changes = vec![Change {
        entity: Entity::Config,
        entity_id: source_id,
        field: "root_path".into(),
        old_value: Some(old),
        new_value: Some(new_root.to_owned()),
    }];
    // Entidade `config` guarda a raiz; as situações são de faixas.
    for r in revalidated {
        let before: Option<String> = tx
            .query_row("SELECT status FROM track WHERE id = ?1", [r.track.0], |x| {
                x.get(0)
            })
            .optional()?;
        let Some(before) = before.filter(|b| b != r.status) else {
            continue;
        };
        tx.execute(
            "UPDATE track SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![r.track.0, r.status, now],
        )?;
        changes.push(Change {
            entity: Entity::Track,
            entity_id: r.track.0,
            field: "status".into(),
            old_value: Some(before),
            new_value: Some(r.status.into()),
        });
    }
    let tracks: Vec<TrackId> = changes
        .iter()
        .filter(|c| c.entity == Entity::Track)
        .map(|c| TrackId(c.entity_id))
        .collect();
    let args = format!(r#"{{"count":{}}}"#, tracks.len());
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Config,
            origin,
            description_key: "history-remap-source",
            description_args_json: Some(&args),
            screen: Some("relocate"),
            at_unix: now,
        },
        &changes,
    )?;
    tx.commit()?;
    Ok(ActionSummary {
        id: action,
        description_key: "history-remap-source".into(),
        args_json: Some(args),
        tracks,
    })
}

/// Reaplica uma alteração de relocalização ao desfazer (`back`) ou refazer.
/// Devolve `true` se o campo era de relocalização (tratado aqui).
#[allow(clippy::too_many_arguments)]
pub(crate) fn replay_change(
    tx: &Transaction<'_>,
    entity: &str,
    id: i64,
    field: &str,
    old: Option<&str>,
    new: Option<&str>,
    back: bool,
    now: i64,
) -> Result<bool> {
    let target = if back { old } else { new };
    match (entity, field) {
        ("config", "root_path") => {
            tx.execute(
                "UPDATE source SET root_path = ?1 WHERE id = ?2",
                params![target, id],
            )?;
        }
        ("config", "excluded") => {
            tx.execute(
                "UPDATE source SET excluded = ?1 WHERE id = ?2",
                params![target == Some("1"), id],
            )?;
        }
        ("track", "location") => {
            if let Some((source, rel)) = target.and_then(|t| t.split_once('|')) {
                tx.execute(
                    "UPDATE track SET source_id = ?1, rel_path = ?2, updated_at = ?3 WHERE id = ?4",
                    params![source.parse::<i64>().unwrap_or(0), rel, now, id],
                )?;
            }
        }
        ("track", DISMISS_FIELD) => {
            if target == Some("1") {
                tx.execute(
                    "INSERT OR IGNORE INTO missing_dismissed (track_id, at) VALUES (?1, ?2)",
                    params![id, now],
                )?;
            } else {
                tx.execute("DELETE FROM missing_dismissed WHERE track_id = ?1", [id])?;
            }
        }
        ("track", "status") => {
            tx.execute(
                "UPDATE track SET status = ?1, updated_at = ?2 WHERE id = ?3",
                params![target, now, id],
            )?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit::{redo, undo},
        library::{ScannedTrack, ensure_source, mark_missing, upsert_scanned},
    };

    fn track(rel: &str, hash: &str) -> ScannedTrack {
        ScannedTrack {
            rel_path: rel.into(),
            quick_hash: hash.into(),
            file_size: 100,
            mtime: 1,
            format: "wav".into(),
            ..Default::default()
        }
    }

    /// Duas faixas na fonte `/m`; a primeira some do disco.
    fn seed() -> (Connection, i64) {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        upsert_scanned(
            &tx,
            src,
            &[track("antigo/a.wav", "ha"), track("b.wav", "hb")],
            0,
        )
        .unwrap();
        mark_missing(&tx, &[TrackId(1)], 1).unwrap();
        tx.commit().unwrap();
        (conn, src)
    }

    fn rel_of(conn: &Connection, id: i64) -> (String, String) {
        conn.query_row(
            "SELECT rel_path, status FROM track WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    }

    #[test]
    fn dismissing_missing_hides_from_count_and_undoes() {
        let (mut conn, _) = seed();
        assert_eq!(crate::library::stats(&conn).unwrap().missing_files, 1);
        // Faixa que não está ausente não é dispensada.
        assert!(
            set_dismissed(&mut conn, &[TrackId(2)], true, &Origin::User, 5)
                .unwrap()
                .is_none()
        );
        let a = set_dismissed(&mut conn, &[TrackId(1)], true, &Origin::User, 5)
            .unwrap()
            .unwrap();
        assert_eq!(a.description_key, "history-missing-dismiss");
        assert_eq!(crate::library::stats(&conn).unwrap().missing_files, 0);

        undo(&mut conn, 6).unwrap().unwrap();
        assert_eq!(crate::library::stats(&conn).unwrap().missing_files, 1);
        redo(&mut conn, 7).unwrap().unwrap();
        assert_eq!(crate::library::stats(&conn).unwrap().missing_files, 0);

        // Voltou e sumiu de novo: volta a ser cobrada.
        let tx = conn.transaction().unwrap();
        upsert_scanned(&tx, 1, &[track("antigo/a.wav", "ha")], 8).unwrap();
        mark_missing(&tx, &[TrackId(1)], 9).unwrap();
        tx.commit().unwrap();
        assert_eq!(crate::library::stats(&conn).unwrap().missing_files, 1);
    }

    #[test]
    fn missing_list_and_relink_with_undo_redo() {
        let (mut conn, _) = seed();
        let missing = missing_tracks(&conn, None).unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].rel_path, "antigo/a.wav");

        let (action, skipped) = relink(
            &mut conn,
            &[(TrackId(1), PathBuf::from("/m/novo/A.wav"))],
            &Origin::User,
            5,
        )
        .unwrap();
        assert_eq!(skipped, vec![]);
        assert_eq!(action.unwrap().description_key, "history-relink");
        assert_eq!(rel_of(&conn, 1), ("novo/A.wav".into(), "ok".into()));
        assert_eq!(missing_tracks(&conn, None).unwrap(), vec![]);

        undo(&mut conn, 6).unwrap().unwrap();
        assert_eq!(rel_of(&conn, 1), ("antigo/a.wav".into(), "missing".into()));
        redo(&mut conn, 7).unwrap().unwrap();
        assert_eq!(rel_of(&conn, 1), ("novo/A.wav".into(), "ok".into()));
    }

    #[test]
    fn rejects_outside_sources_and_not_missing_and_occupied_with_user_data() {
        let (mut conn, _) = seed();
        let (a, skipped) = relink(
            &mut conn,
            &[
                (TrackId(1), PathBuf::from("/outra/pasta/a.wav")),
                (TrackId(2), PathBuf::from("/m/c.wav")),
            ],
            &Origin::User,
            5,
        )
        .unwrap();
        assert!(a.is_none());
        assert_eq!(
            skipped,
            vec![
                (TrackId(1), Skipped::OutsideSources),
                (TrackId(2), Skipped::NotMissing)
            ]
        );

        // O endereço novo já tem uma faixa (a mesma música escaneada de novo). Com nota, não some.
        conn.execute("UPDATE track SET rating = 4 WHERE id = 2", [])
            .unwrap();
        let (a, skipped) = relink(
            &mut conn,
            &[(TrackId(1), PathBuf::from("/m/b.wav"))],
            &Origin::User,
            6,
        )
        .unwrap();
        assert!(a.is_none());
        assert_eq!(skipped, vec![(TrackId(1), Skipped::Occupied)]);
    }

    #[test]
    fn a_pristine_duplicate_at_the_new_address_is_merged_into_the_old_track() {
        let (mut conn, _) = seed();
        // A faixa 2 é só dado de escaneamento do mesmo arquivo movido: a antiga (1) fica com ele.
        let (a, _) = relink(
            &mut conn,
            &[(TrackId(1), PathBuf::from("/m/b.wav"))],
            &Origin::User,
            5,
        )
        .unwrap();
        assert!(a.is_some());
        assert_eq!(rel_of(&conn, 1), ("b.wav".into(), "ok".into()));
        let n: i64 = conn
            .query_row("SELECT count(*) FROM track", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn overview_counts_tracks_and_missing_per_source() {
        let (conn, src) = seed();
        let other = ensure_source(&conn, "/x", 0).unwrap();
        conn.execute("UPDATE source SET excluded = 1 WHERE id = ?1", [other])
            .unwrap();
        assert_eq!(
            source_overview(&conn).unwrap(),
            vec![SourceOverview {
                id: src,
                root: "/m".into(),
                tracks: 2,
                missing: 1
            }],
            "fonte excluída fica de fora"
        );
    }

    #[test]
    fn remap_root_updates_statuses_and_undoes() {
        let (mut conn, src) = seed();
        let reval = [
            Revalidated {
                track: TrackId(1),
                status: "ok",
            },
            Revalidated {
                track: TrackId(2),
                status: "to_review",
            },
        ];
        remap_root(&mut conn, src, "/Volumes/HD/m", &reval, &Origin::User, 5).unwrap();
        let root: String = conn
            .query_row("SELECT root_path FROM source", [], |r| r.get(0))
            .unwrap();
        assert_eq!(root, "/Volumes/HD/m");
        assert_eq!(rel_of(&conn, 1).1, "ok");
        assert_eq!(rel_of(&conn, 2).1, "to_review");

        undo(&mut conn, 6).unwrap().unwrap();
        let root: String = conn
            .query_row("SELECT root_path FROM source", [], |r| r.get(0))
            .unwrap();
        assert_eq!(root, "/m");
        assert_eq!(
            (rel_of(&conn, 1).1, rel_of(&conn, 2).1),
            ("missing".into(), "ok".into())
        );

        assert!(remap_root(&mut conn, 99, "/x", &[], &Origin::User, 7).is_err());
    }

    #[test]
    fn source_lookup_prefers_the_most_specific_root_and_keeps_case() {
        let roots = vec![
            (1, "D:/Musicas".to_owned()),
            (2, "D:\\Musicas\\Packs".to_owned()),
        ];
        assert_eq!(
            locate_in_sources(
                &roots,
                Path::new("d:\\musicas\\Packs\\House\\Losing It.WAV")
            ),
            Some((2, "House/Losing It.WAV".to_owned()))
        );
        assert_eq!(
            locate_in_sources(&roots, Path::new("D:/Musicas/a.wav")),
            Some((1, "a.wav".to_owned()))
        );
        assert_eq!(
            locate_in_sources(&roots, Path::new("D:/MusicasX/a.wav")),
            None
        );
    }
}
