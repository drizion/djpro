//! Playlists manuais e pastas de playlists (spec §10): o DJ organiza a biblioteca sem mexer nos
//! arquivos, para quem deixa tudo numa pasta só.
//!
//! Usam a tabela `playlist` (linhas sem `smart_query`) e `playlist_track` (ordem em `position`).
//! Uma pasta de playlists (`is_folder`) só agrupa outras e não tem faixas. Cada mudança é uma
//! ação do histórico (entidade `playlist`, campo `manual`) que guarda a foto inteira da playlist
//! antes e depois (`{name, parent_id, is_folder, tracks}`; vazio = não existe), então desfazer e
//! refazer são o mesmo `replay` das demais. Apagar uma pasta registra uma foto por item do
//! subárvore. Ids nunca são reaproveitados.

use djpro_core::history::{ActionKind, Change, Entity, Origin};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    edit::ActionSummary,
    history::{NewAction, record_in},
};

/// Campo do `change_log` das mudanças de playlists manuais.
pub(crate) const FIELD: &str = "manual";

/// Uma playlist manual ou pasta, para a barra lateral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManualPlaylist {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub is_folder: bool,
    /// Faixas na playlist (0 numa pasta).
    pub count: i64,
}

/// O que o histórico guarda de uma playlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Snapshot {
    name: String,
    parent_id: Option<i64>,
    is_folder: bool,
    tracks: Vec<i64>,
}

fn invalid(field: &'static str, value: impl Into<String>) -> Error {
    Error::Invalid {
        field,
        value: value.into(),
    }
}

fn clean_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 80 {
        return Err(invalid("name", name));
    }
    Ok(n.to_owned())
}

/// Todas as playlists manuais e pastas, por nome (a UI monta a árvore pelo `parent_id`).
pub fn list(conn: &Connection) -> Result<Vec<ManualPlaylist>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.parent_id, p.name, p.is_folder,
                (SELECT count(*) FROM playlist_track t WHERE t.playlist_id = p.id)
         FROM playlist p WHERE p.smart_query IS NULL
         ORDER BY p.name COLLATE NOCASE, p.id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ManualPlaylist {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                name: r.get(2)?,
                is_folder: r.get::<_, i64>(3)? != 0,
                count: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Ids das faixas da playlist, na ordem dela.
pub fn track_ids(conn: &Connection, id: i64) -> Result<Vec<i64>> {
    let mut stmt = conn
        .prepare("SELECT track_id FROM playlist_track WHERE playlist_id = ?1 ORDER BY position")?;
    Ok(stmt
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?)
}

fn snapshot(conn: &Connection, id: i64) -> Result<Option<Snapshot>> {
    let head = conn
        .query_row(
            "SELECT name, parent_id, is_folder FROM playlist
             WHERE id = ?1 AND smart_query IS NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)),
        )
        .optional()?;
    let Some((name, parent_id, is_folder)) = head else {
        return Ok(None);
    };
    Ok(Some(Snapshot {
        name,
        parent_id,
        is_folder,
        tracks: track_ids(conn, id)?,
    }))
}

fn write(tx: &Transaction<'_>, id: i64, value: Option<&Snapshot>) -> Result<()> {
    let Some(s) = value else {
        tx.execute(
            "DELETE FROM playlist WHERE id = ?1 AND smart_query IS NULL",
            [id],
        )?;
        return Ok(());
    };
    tx.execute(
        "INSERT INTO playlist (id, name, parent_id, is_folder) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, parent_id = excluded.parent_id,
            is_folder = excluded.is_folder",
        params![id, s.name, s.parent_id, i64::from(s.is_folder)],
    )?;
    tx.execute("DELETE FROM playlist_track WHERE playlist_id = ?1", [id])?;
    let mut ins = tx.prepare(
        "INSERT INTO playlist_track (playlist_id, track_id, position)
         SELECT ?1, id, ?3 FROM track WHERE id = ?2",
    )?;
    // Faixas que já não existem ficam de fora; as posições seguem contínuas.
    let mut pos = 0_i64;
    for t in &s.tracks {
        pos += i64::try_from(ins.execute(params![id, t, pos])?).unwrap_or(0);
    }
    Ok(())
}

fn to_json(s: Option<&Snapshot>) -> Option<String> {
    s.and_then(|s| serde_json::to_string(s).ok())
}

/// Grava as mudanças (`(id, antes, depois)`, em ordem) e a ação, na mesma transação.
fn commit(
    conn: &mut Connection,
    edits: &[(i64, Option<Snapshot>, Option<Snapshot>)],
    key: &str,
    args: &serde_json::Value,
    now: i64,
) -> Result<ActionSummary> {
    let args = args.to_string();
    let tx = conn.transaction()?;
    for (id, _, new) in edits {
        write(&tx, *id, new.as_ref())?;
    }
    let changes: Vec<Change> = edits
        .iter()
        .map(|(id, old, new)| Change {
            entity: Entity::Playlist,
            entity_id: *id,
            field: FIELD.into(),
            old_value: to_json(old.as_ref()),
            new_value: to_json(new.as_ref()),
        })
        .collect();
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Playlist,
            origin: &Origin::User,
            description_key: key,
            description_args_json: Some(&args),
            screen: Some("library"),
            at_unix: now,
        },
        &changes,
    )?;
    tx.commit()?;
    Ok(ActionSummary {
        id: action,
        description_key: key.to_owned(),
        args_json: Some(args),
        tracks: Vec::new(),
    })
}

/// Falha se já existe irmão (mesma pasta) com o mesmo nome, sem diferenciar maiúsculas.
fn ensure_free_name(
    conn: &Connection,
    parent: Option<i64>,
    name: &str,
    except: Option<i64>,
) -> Result<()> {
    let taken: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM playlist
            WHERE smart_query IS NULL AND parent_id IS ?1 AND id IS NOT ?3
              AND name = ?2 COLLATE NOCASE)",
        params![parent, name, except],
        |r| r.get(0),
    )?;
    if taken {
        return Err(invalid("name", name));
    }
    Ok(())
}

fn ensure_folder(conn: &Connection, parent: Option<i64>) -> Result<()> {
    let Some(p) = parent else { return Ok(()) };
    match snapshot(conn, p)? {
        Some(s) if s.is_folder => Ok(()),
        _ => Err(invalid("parent_id", p.to_string())),
    }
}

/// Cria uma playlist (ou pasta de playlists) vazia, na raiz ou dentro de uma pasta.
pub fn create(
    conn: &mut Connection,
    name: &str,
    parent_id: Option<i64>,
    is_folder: bool,
    now: i64,
) -> Result<(i64, ActionSummary)> {
    let name = clean_name(name)?;
    ensure_folder(conn, parent_id)?;
    ensure_free_name(conn, parent_id, &name, None)?;
    let id: i64 = conn.query_row(
        "SELECT max(coalesce((SELECT max(id) FROM playlist), 0),
                    coalesce((SELECT max(entity_id) FROM change_log WHERE entity = 'playlist'), 0)) + 1",
        [],
        |r| r.get(0),
    )?;
    let snap = Snapshot {
        name: name.clone(),
        parent_id,
        is_folder,
        tracks: Vec::new(),
    };
    let key = if is_folder {
        "history-playlist-folder-create"
    } else {
        "history-playlist-create"
    };
    let a = commit(
        conn,
        &[(id, None, Some(snap))],
        key,
        &serde_json::json!({ "name": name }),
        now,
    )?;
    Ok((id, a))
}

/// Renomeia. `None` se o nome não mudou ou a playlist não existe.
pub fn rename(
    conn: &mut Connection,
    id: i64,
    name: &str,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let Some(old) = snapshot(conn, id)? else {
        return Ok(None);
    };
    let name = clean_name(name)?;
    if name == old.name {
        return Ok(None);
    }
    ensure_free_name(conn, old.parent_id, &name, Some(id))?;
    let new = Snapshot {
        name: name.clone(),
        ..old.clone()
    };
    commit(
        conn,
        &[(id, Some(old), Some(new))],
        "history-playlist-rename",
        &serde_json::json!({ "name": name }),
        now,
    )
    .map(Some)
}

/// Move para outra pasta (ou para a raiz com `None`). Não deixa uma pasta entrar em si mesma.
pub fn move_to(
    conn: &mut Connection,
    id: i64,
    parent_id: Option<i64>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let Some(old) = snapshot(conn, id)? else {
        return Ok(None);
    };
    if old.parent_id == parent_id {
        return Ok(None);
    }
    ensure_folder(conn, parent_id)?;
    if let Some(p) = parent_id
        && (p == id || subtree(conn, id)?.contains(&p))
    {
        return Err(invalid("parent_id", p.to_string()));
    }
    ensure_free_name(conn, parent_id, &old.name, Some(id))?;
    let new = Snapshot {
        parent_id,
        ..old.clone()
    };
    let args = serde_json::json!({ "name": old.name });
    commit(
        conn,
        &[(id, Some(old), Some(new))],
        "history-playlist-move",
        &args,
        now,
    )
    .map(Some)
}

/// `id` e todos os descendentes, pais antes dos filhos.
fn subtree(conn: &Connection, id: i64) -> Result<Vec<i64>> {
    let mut out = vec![id];
    let mut i = 0;
    while i < out.len() {
        let mut stmt = conn.prepare(
            "SELECT id FROM playlist WHERE parent_id = ?1 AND smart_query IS NULL ORDER BY id",
        )?;
        let kids: Vec<i64> = stmt
            .query_map([out[i]], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        out.extend(kids);
        i += 1;
    }
    Ok(out)
}

/// Apaga a playlist ou a pasta com tudo que está dentro. As faixas da biblioteca não são tocadas.
pub fn delete(conn: &mut Connection, id: i64, now: i64) -> Result<Option<ActionSummary>> {
    let Some(head) = snapshot(conn, id)? else {
        return Ok(None);
    };
    let mut edits = Vec::new();
    // Filhos primeiro: desfazer (ordem inversa) recria o pai antes dos filhos.
    for item in subtree(conn, id)?.into_iter().rev() {
        let old = snapshot(conn, item)?;
        edits.push((item, old, None));
    }
    commit(
        conn,
        &edits,
        "history-playlist-delete",
        &serde_json::json!({ "name": head.name }),
        now,
    )
    .map(Some)
}

/// Edita as faixas de uma playlist (não de pasta) a partir da lista atual.
fn edit_tracks(
    conn: &mut Connection,
    id: i64,
    key: &str,
    now: i64,
    f: impl FnOnce(&Connection, &mut Vec<i64>) -> Result<()>,
) -> Result<Option<ActionSummary>> {
    let Some(old) = snapshot(conn, id)? else {
        return Ok(None);
    };
    if old.is_folder {
        return Err(invalid("playlist_id", id.to_string()));
    }
    let mut tracks = old.tracks.clone();
    f(conn, &mut tracks)?;
    if tracks == old.tracks {
        return Ok(None);
    }
    let args = serde_json::json!({
        "name": old.name,
        "count": tracks.len().abs_diff(old.tracks.len()).max(1),
    });
    let new = Snapshot {
        tracks,
        ..old.clone()
    };
    commit(conn, &[(id, Some(old), Some(new))], key, &args, now).map(Some)
}

/// Põe faixas no fim da playlist. Faixas que já estão nela ou que não existem são ignoradas.
pub fn add_tracks(
    conn: &mut Connection,
    id: i64,
    ids: &[i64],
    now: i64,
) -> Result<Option<ActionSummary>> {
    edit_tracks(conn, id, "history-playlist-add", now, |c, tracks| {
        for &t in ids {
            let exists: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM track WHERE id = ?1)",
                [t],
                |r| r.get(0),
            )?;
            if exists && !tracks.contains(&t) {
                tracks.push(t);
            }
        }
        Ok(())
    })
}

/// Tira faixas da playlist (continuam na biblioteca).
pub fn remove_tracks(
    conn: &mut Connection,
    id: i64,
    ids: &[i64],
    now: i64,
) -> Result<Option<ActionSummary>> {
    edit_tracks(conn, id, "history-playlist-remove", now, |_, tracks| {
        tracks.retain(|t| !ids.contains(t));
        Ok(())
    })
}

/// Move um bloco de faixas para a posição `to` (0 = início), mantendo a ordem relativa entre elas.
/// `to` conta as faixas que ficam depois de tirar o bloco; passar do fim manda para o fim.
pub fn move_tracks(
    conn: &mut Connection,
    id: i64,
    ids: &[i64],
    to: usize,
    now: i64,
) -> Result<Option<ActionSummary>> {
    edit_tracks(conn, id, "history-playlist-reorder", now, |_, tracks| {
        let block: Vec<i64> = tracks.iter().copied().filter(|t| ids.contains(t)).collect();
        tracks.retain(|t| !ids.contains(t));
        let at = to.min(tracks.len());
        tracks.splice(at..at, block);
        Ok(())
    })
}

/// Desfazer/refazer de uma mudança de playlist manual (chamado por [`crate::edit`]).
pub(crate) fn replay_change(
    tx: &Transaction<'_>,
    id: i64,
    old: Option<&str>,
    new: Option<&str>,
    back: bool,
) -> Result<()> {
    let target = if back { old } else { new };
    let snap: Option<Snapshot> = target.and_then(|v| serde_json::from_str(v).ok());
    write(tx, id, snap.as_ref())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit::{redo, undo},
        library::{ScannedTrack, ensure_source, upsert_scanned},
    };

    fn seed() -> (Connection, Vec<i64>) {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |n: &str| ScannedTrack {
            rel_path: n.into(),
            quick_hash: n.into(),
            format: "wav".into(),
            ..Default::default()
        };
        upsert_scanned(&tx, src, &[mk("a"), mk("b"), mk("c"), mk("d")], 0).unwrap();
        tx.commit().unwrap();
        let ids = conn
            .prepare("SELECT id FROM track ORDER BY rel_path")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        (conn, ids)
    }

    #[test]
    fn tracks_add_remove_reorder_with_undo() {
        let (mut conn, t) = seed();
        let (p, _) = create(&mut conn, " Aquecimento ", None, false, 1).unwrap();
        add_tracks(&mut conn, p, &[t[0], t[1], t[2], t[0], 9999], 2)
            .unwrap()
            .unwrap();
        assert_eq!(track_ids(&conn, p).unwrap(), vec![t[0], t[1], t[2]]);
        assert!(add_tracks(&mut conn, p, &[t[0]], 3).unwrap().is_none());

        move_tracks(&mut conn, p, &[t[2]], 0, 4).unwrap().unwrap();
        assert_eq!(track_ids(&conn, p).unwrap(), vec![t[2], t[0], t[1]]);
        remove_tracks(&mut conn, p, &[t[0]], 5).unwrap().unwrap();
        assert_eq!(list(&conn).unwrap()[0].count, 2);

        undo(&mut conn, 6).unwrap().unwrap();
        assert_eq!(track_ids(&conn, p).unwrap(), vec![t[2], t[0], t[1]]);
        undo(&mut conn, 7).unwrap().unwrap();
        assert_eq!(track_ids(&conn, p).unwrap(), vec![t[0], t[1], t[2]]);
        redo(&mut conn, 8).unwrap().unwrap();
        assert_eq!(track_ids(&conn, p).unwrap(), vec![t[2], t[0], t[1]]);
    }

    #[test]
    fn folders_rename_move_delete_and_undo_restore_the_tree() {
        let (mut conn, t) = seed();
        let (f, _) = create(&mut conn, "Sets", None, true, 1).unwrap();
        let (p, _) = create(&mut conn, "Sexta", Some(f), false, 2).unwrap();
        add_tracks(&mut conn, p, &[t[1], t[3]], 3).unwrap().unwrap();

        // Nome repetido entre irmãos, pai que não é pasta, ciclo e faixas em pasta: erro.
        assert!(create(&mut conn, "sexta", Some(f), false, 4).is_err());
        assert!(create(&mut conn, "x", Some(p), false, 4).is_err());
        assert!(move_to(&mut conn, f, Some(f), 4).is_err());
        assert!(add_tracks(&mut conn, f, &[t[0]], 4).is_err());
        assert!(create(&mut conn, "  ", None, false, 4).is_err());

        rename(&mut conn, p, "Sábado", 5).unwrap().unwrap();
        assert!(rename(&mut conn, p, "Sábado", 6).unwrap().is_none());
        move_to(&mut conn, p, None, 7).unwrap().unwrap();
        move_to(&mut conn, p, Some(f), 8).unwrap().unwrap();

        delete(&mut conn, f, 9).unwrap().unwrap();
        assert!(list(&conn).unwrap().is_empty());
        undo(&mut conn, 10).unwrap().unwrap();
        let l = list(&conn).unwrap();
        assert_eq!(l.len(), 2);
        let back = l.iter().find(|x| x.id == p).unwrap();
        assert_eq!(
            (back.name.as_str(), back.parent_id, back.count),
            ("Sábado", Some(f), 2)
        );
        redo(&mut conn, 11).unwrap().unwrap();
        assert!(list(&conn).unwrap().is_empty());
    }

    #[test]
    fn ids_are_never_reused_and_smart_lists_stay_apart() {
        let (mut conn, _) = seed();
        let (a, _) = create(&mut conn, "A", None, false, 1).unwrap();
        delete(&mut conn, a, 2).unwrap().unwrap();
        let (b, _) = create(&mut conn, "B", None, false, 3).unwrap();
        assert!(b > a);
        crate::playlists::create(&mut conn, "Inteligente", "{}", 4).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1, "só as manuais");
    }
}
