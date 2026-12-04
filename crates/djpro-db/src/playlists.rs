//! Listas inteligentes (spec §10.1): filtros da biblioteca salvos com um nome, na tabela
//! `playlist` (coluna `smart_query`). A lista não guarda faixas: o filtro é refeito a cada vez,
//! então faixas novas que se encaixam aparecem sozinhas.
//!
//! O filtro é o JSON da consulta da Biblioteca (o mesmo formato de [`TrackQuery`], sem
//! paginação). Criar, renomear, trocar o filtro e apagar são ações do histórico (entidade
//! `playlist`, campo `smart`, valor `{"name":…,"query":…}`; vazio = a lista não existe).

use djpro_core::history::{ActionKind, Change, Entity, Origin};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    edit::ActionSummary,
    history::{NewAction, record_in},
    query::{TrackQuery, count_tracks},
};

/// Uma lista inteligente, com quantas faixas ela tem agora.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SmartList {
    pub id: i64,
    pub name: String,
    /// JSON da consulta.
    pub query: String,
    pub count: i64,
}

/// O que o histórico guarda de uma lista.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Snapshot {
    name: String,
    query: String,
}

/// O filtro precisa ser um objeto JSON que a Biblioteca entende.
fn parse(query: &str) -> Result<TrackQuery> {
    let invalid = || Error::Invalid {
        field: "smart_query",
        value: query.chars().take(200).collect(),
    };
    let v: serde_json::Value = serde_json::from_str(query).map_err(|_| invalid())?;
    if !v.is_object() {
        return Err(invalid());
    }
    serde_json::from_value(v).map_err(|_| invalid())
}

fn clean_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 80 {
        return Err(Error::Invalid {
            field: "name",
            value: name.to_owned(),
        });
    }
    Ok(n.to_owned())
}

/// Todas as listas inteligentes, por nome, com a contagem atual.
pub fn list(conn: &Connection) -> Result<Vec<SmartList>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, smart_query FROM playlist WHERE smart_query IS NOT NULL
         ORDER BY name COLLATE NOCASE, id",
    )?;
    let rows: Vec<(i64, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    rows.into_iter()
        .map(|(id, name, query)| {
            // Filtro estragado (não deveria acontecer) conta como vazio, sem derrubar a lista.
            let count = parse(&query).map_or(Ok(0), |q| count_tracks(conn, &q))?;
            Ok(SmartList {
                id,
                name,
                query,
                count,
            })
        })
        .collect()
}

fn snapshot(conn: &Connection, id: i64) -> Result<Option<Snapshot>> {
    Ok(conn
        .query_row(
            "SELECT name, smart_query FROM playlist WHERE id = ?1 AND smart_query IS NOT NULL",
            [id],
            |r| {
                Ok(Snapshot {
                    name: r.get(0)?,
                    query: r.get(1)?,
                })
            },
        )
        .optional()?)
}

fn write(tx: &Transaction<'_>, id: i64, value: Option<&Snapshot>) -> Result<()> {
    match value {
        Some(s) => {
            tx.execute(
                "INSERT INTO playlist (id, name, smart_query) VALUES (?1, ?2, ?3)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name,
                    smart_query = excluded.smart_query",
                params![id, s.name, s.query],
            )?;
        }
        None => {
            tx.execute(
                "DELETE FROM playlist WHERE id = ?1 AND smart_query IS NOT NULL",
                [id],
            )?;
        }
    }
    Ok(())
}

fn to_json(s: Option<&Snapshot>) -> Option<String> {
    s.and_then(|s| serde_json::to_string(s).ok())
}

/// Grava a mudança e a ação no histórico, na mesma transação.
fn change(
    conn: &mut Connection,
    id: i64,
    old: Option<&Snapshot>,
    new: Option<&Snapshot>,
    key: &str,
    now: i64,
) -> Result<ActionSummary> {
    let name = new.or(old).map(|s| s.name.clone()).unwrap_or_default();
    let args = serde_json::json!({ "name": name }).to_string();
    let tx = conn.transaction()?;
    write(&tx, id, new)?;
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
        &[Change {
            entity: Entity::Playlist,
            entity_id: id,
            field: "smart".into(),
            old_value: to_json(old),
            new_value: to_json(new),
        }],
    )?;
    tx.commit()?;
    Ok(ActionSummary {
        id: action,
        description_key: key.to_owned(),
        args_json: Some(args),
        tracks: Vec::new(),
    })
}

/// Salva um filtro como lista inteligente. Devolve o id e a ação.
pub fn create(
    conn: &mut Connection,
    name: &str,
    query: &str,
    now: i64,
) -> Result<(i64, ActionSummary)> {
    parse(query)?;
    let snap = Snapshot {
        name: clean_name(name)?,
        query: query.to_owned(),
    };
    // Id novo, nunca reaproveitado (um "refazer" antigo pode recriar o anterior).
    let id: i64 = conn.query_row(
        "SELECT max(coalesce((SELECT max(id) FROM playlist), 0),
                    coalesce((SELECT max(entity_id) FROM change_log WHERE entity = 'playlist'), 0)) + 1",
        [],
        |r| r.get(0),
    )?;
    let a = change(conn, id, None, Some(&snap), "history-smart-create", now)?;
    Ok((id, a))
}

/// Renomeia e/ou troca o filtro. `None` se nada mudou ou a lista não existe.
pub fn update(
    conn: &mut Connection,
    id: i64,
    name: Option<&str>,
    query: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let Some(old) = snapshot(conn, id)? else {
        return Ok(None);
    };
    let mut new = old.clone();
    if let Some(n) = name {
        new.name = clean_name(n)?;
    }
    if let Some(q) = query {
        parse(q)?;
        q.clone_into(&mut new.query);
    }
    if new == old {
        return Ok(None);
    }
    let key = if new.query == old.query {
        "history-smart-rename"
    } else {
        "history-smart-update"
    };
    change(conn, id, Some(&old), Some(&new), key, now).map(Some)
}

/// Apaga a lista (as faixas não são tocadas).
pub fn delete(conn: &mut Connection, id: i64, now: i64) -> Result<Option<ActionSummary>> {
    let Some(old) = snapshot(conn, id)? else {
        return Ok(None);
    };
    change(conn, id, Some(&old), None, "history-smart-delete", now).map(Some)
}

/// Desfazer/refazer de uma mudança de lista (chamado por [`crate::edit`]).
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

    fn seed() -> Connection {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |n: &str, bpm: Option<f64>| ScannedTrack {
            rel_path: n.into(),
            quick_hash: n.into(),
            format: "wav".into(),
            bpm,
            ..Default::default()
        };
        upsert_scanned(
            &tx,
            src,
            &[
                mk("a", Some(124.0)),
                mk("b", Some(126.0)),
                mk("c", Some(140.0)),
            ],
            0,
        )
        .unwrap();
        tx.commit().unwrap();
        conn
    }

    const WARMUP: &str = r#"{"bpm_ranges":[[120,128]],"sort":"bpm"}"#;

    #[test]
    fn create_count_rename_update_delete_with_undo() {
        let mut conn = seed();
        let (id, _) = create(&mut conn, "  Aquecimento ", WARMUP, 1).unwrap();
        let l = list(&conn).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(
            (l[0].id, l[0].name.as_str(), l[0].count),
            (id, "Aquecimento", 2)
        );

        assert!(
            update(&mut conn, id, Some("Aquecimento"), None, 2)
                .unwrap()
                .is_none()
        );
        let a = update(&mut conn, id, Some("Abertura"), None, 3)
            .unwrap()
            .unwrap();
        assert_eq!(a.description_key, "history-smart-rename");
        update(
            &mut conn,
            id,
            None,
            Some(r#"{"bpm_ranges":[[130,150]]}"#),
            4,
        )
        .unwrap()
        .unwrap();
        assert_eq!(list(&conn).unwrap()[0].count, 1);

        delete(&mut conn, id, 5).unwrap().unwrap();
        assert_eq!(list(&conn).unwrap(), vec![]);
        undo(&mut conn, 6).unwrap().unwrap();
        assert_eq!(list(&conn).unwrap()[0].count, 1, "voltou com o filtro novo");
        undo(&mut conn, 7).unwrap().unwrap();
        undo(&mut conn, 8).unwrap().unwrap();
        let l = list(&conn).unwrap();
        assert_eq!((l[0].name.as_str(), l[0].count), ("Aquecimento", 2));
        undo(&mut conn, 9).unwrap().unwrap();
        assert_eq!(list(&conn).unwrap(), vec![], "desfez a criação");
        redo(&mut conn, 10).unwrap().unwrap();
        assert_eq!(
            list(&conn).unwrap()[0].id,
            id,
            "refazer recria com o mesmo id"
        );
    }

    #[test]
    fn rejects_bad_names_and_filters() {
        let mut conn = seed();
        assert!(create(&mut conn, " ", WARMUP, 1).is_err());
        assert!(create(&mut conn, "x", "não é json", 1).is_err());
        assert!(create(&mut conn, "x", "[1,2]", 1).is_err());
        assert!(create(&mut conn, "x", r#"{"sort":"inexistente"}"#, 1).is_err());
        assert_eq!(list(&conn).unwrap(), vec![]);
    }
}
