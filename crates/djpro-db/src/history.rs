//! Repositório do histórico (spec §4.4). Serve de modelo para os demais repositórios:
//! funções livres que recebem a conexão/transação, sem estado próprio.

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::ActionId,
};
use rusqlite::{Connection, params};

use crate::Result;

/// Dados de uma ação a registrar.
#[derive(Debug, Clone)]
pub struct NewAction<'a> {
    pub kind: ActionKind,
    pub origin: &'a Origin,
    /// Chave i18n da descrição, ex.: `historico-genero-alterado`.
    pub description_key: &'a str,
    pub description_args_json: Option<&'a str>,
    pub screen: Option<&'a str>,
    pub at_unix: i64,
}

/// Registra uma ação e suas alterações de forma atômica (transação própria).
pub fn record(
    conn: &mut Connection,
    action: &NewAction<'_>,
    changes: &[Change],
) -> Result<ActionId> {
    let tx = conn.transaction()?;
    let id = record_in(&tx, action, changes)?;
    tx.commit()?;
    Ok(id)
}

/// Registra dentro de uma transação já aberta: use junto com a mudança que a ação descreve,
/// para que dado e histórico sejam gravados juntos ou nenhum dos dois.
pub fn record_in(
    tx: &rusqlite::Transaction<'_>,
    action: &NewAction<'_>,
    changes: &[Change],
) -> Result<ActionId> {
    tx.execute(
        "INSERT INTO history_action (at, kind, description_key, description_args_json, origin, screen)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            action.at_unix,
            action.kind.as_str(),
            action.description_key,
            action.description_args_json,
            action.origin.to_db(),
            action.screen,
        ],
    )?;
    let id = ActionId(tx.last_insert_rowid());
    {
        let mut stmt = tx.prepare(
            "INSERT INTO change_log (action_id, entity, entity_id, field, old_value, new_value)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for c in changes {
            stmt.execute(params![
                id.0,
                c.entity.as_str(),
                c.entity_id,
                c.field,
                c.old_value,
                c.new_value
            ])?;
        }
    }
    Ok(id)
}

/// Linha do histórico de uma entidade (ex.: uma faixa), da mais recente para a mais antiga.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EntityHistoryEntry {
    pub action: ActionId,
    pub at_unix: i64,
    pub origin: String,
    pub field: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub undone: bool,
}

pub fn for_entity(conn: &Connection, entity: Entity, id: i64) -> Result<Vec<EntityHistoryEntry>> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.at, a.origin, c.field, c.old_value, c.new_value, a.undone_at IS NOT NULL
         FROM change_log c JOIN history_action a ON a.id = c.action_id
         WHERE c.entity = ?1 AND c.entity_id = ?2
         ORDER BY a.at DESC, c.id DESC",
    )?;
    let rows = stmt.query_map(params![entity.as_str(), id], |r| {
        Ok(EntityHistoryEntry {
            action: ActionId(r.get(0)?),
            at_unix: r.get(1)?,
            origin: r.get(2)?,
            field: r.get(3)?,
            old_value: r.get(4)?,
            new_value: r.get(5)?,
            undone: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn records_and_reads_back_by_entity() {
        let mut conn = crate::open_in_memory().unwrap();
        let origin = Origin::Module("bpm".into());
        let action = NewAction {
            kind: ActionKind::Metadata,
            origin: &origin,
            description_key: "historico-bpm-detectado",
            description_args_json: None,
            screen: Some("biblioteca"),
            at_unix: 1_764_000_000,
        };
        let change = Change {
            entity: Entity::Track,
            entity_id: 42,
            field: "bpm".into(),
            old_value: None,
            new_value: Some("125.0".into()),
        };
        let id = record(&mut conn, &action, &[change]).unwrap();

        let h = for_entity(&conn, Entity::Track, 42).unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].action, id);
        assert_eq!(h[0].origin, "module:bpm");
        assert_eq!(h[0].new_value.as_deref(), Some("125.0"));
        assert!(!h[0].undone);
    }
}
