//! Arquivos de áudio que o app copiou para a biblioteca vindos de fora (ex.: faixas novas de um
//! pendrive do Rekordbox, spec §14.2.9): cada faixa entra na biblioteca e o lote inteiro é
//! **uma** ação `file_op` do histórico (desfazer manda as cópias para a lixeira; refazer as traz
//! de volta), como na conversão.

use std::path::PathBuf;

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::{ActionId, TrackId},
};
use rusqlite::{Connection, params};

use crate::{
    Result,
    history::{NewAction, record_in},
    library::{ScannedTrack, upsert_scanned},
};

/// Um arquivo copiado, já lido como se o escaneamento o tivesse achado.
#[derive(Debug, Clone)]
pub struct Copied {
    pub source_id: i64,
    pub scanned: ScannedTrack,
    pub path: PathBuf,
}

/// Registra as cópias: faixas novas e uma ação `file_op` com um arquivo por faixa. Devolve a
/// ação e os ids das faixas novas.
pub fn record_copied(
    conn: &mut Connection,
    items: &[Copied],
    description_key: &str,
    origin: &Origin,
    now: i64,
) -> Result<Option<(ActionId, Vec<TrackId>)>> {
    if items.is_empty() {
        return Ok(None);
    }
    let tx = conn.transaction()?;
    let mut ids = Vec::with_capacity(items.len());
    let mut changes = Vec::with_capacity(items.len());
    for it in items {
        upsert_scanned(&tx, it.source_id, std::slice::from_ref(&it.scanned), now)?;
        let id: i64 = tx.query_row(
            "SELECT id FROM track WHERE source_id = ?1 AND rel_path = ?2",
            params![it.source_id, it.scanned.rel_path],
            |r| r.get(0),
        )?;
        ids.push(TrackId(id));
        changes.push(Change {
            entity: Entity::Track,
            entity_id: id,
            field: "status".into(),
            old_value: None,
            new_value: Some("ok".into()),
        });
    }
    let args = format!(r#"{{"count":{}}}"#, items.len());
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::FileOp,
            origin,
            description_key,
            description_args_json: Some(&args),
            screen: Some("integrations"),
            at_unix: now,
        },
        &changes,
    )?;
    {
        let mut ins = tx.prepare(
            "INSERT INTO file_op (action_id, op, dst_path, state, at) VALUES (?1, 'create', ?2, 'done', ?3)",
        )?;
        for it in items {
            ins.execute(params![action.0, it.path.to_string_lossy(), now])?;
        }
    }
    tx.commit()?;
    Ok(Some((action, ids)))
}
