//! Perfis de exportação (spec §9.4): configurações da tela de Exportação salvas com um nome
//! ("Pendrive XDJ", "Backup HD"), na tabela `export_profile` da área de trabalho.
//!
//! A configuração é o JSON da tela (pastas e nome do arquivo), que o banco só confere por
//! cima: um objeto com `folders` e `name` em lista. Quem a entende é `djpro-export`.
//! Salvar, renomear, trocar e apagar são ações do histórico (entidade `config`, campo
//! `export_profile`, valor `{"name":…,"config":…,"destination":…}`; vazio = o perfil não existe).

use djpro_core::history::{ActionKind, Change, Entity, Origin};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    edit::ActionSummary,
    history::{NewAction, record_in},
};

/// Campo do histórico.
pub(crate) const FIELD: &str = "export_profile";

/// Um perfil salvo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    /// JSON da configuração.
    pub config: String,
    /// Última pasta de destino (vazia = escolher na hora).
    pub destination: String,
}

fn check_config(config: &str) -> Result<()> {
    let ok = serde_json::from_str::<serde_json::Value>(config).is_ok_and(|v| {
        v.get("folders").is_some_and(serde_json::Value::is_array)
            && v.get("name").is_some_and(serde_json::Value::is_array)
    });
    if ok {
        Ok(())
    } else {
        Err(Error::Invalid {
            field: "export_config",
            value: config.chars().take(200).collect(),
        })
    }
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

/// Todos os perfis, por nome.
pub fn list(conn: &Connection) -> Result<Vec<Profile>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, config, destination FROM export_profile ORDER BY name COLLATE NOCASE, id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Profile {
                id: r.get(0)?,
                name: r.get(1)?,
                config: r.get(2)?,
                destination: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn get(conn: &Connection, id: i64) -> Result<Option<Profile>> {
    Ok(conn
        .query_row(
            "SELECT name, config, destination FROM export_profile WHERE id = ?1",
            [id],
            |r| {
                Ok(Profile {
                    id,
                    name: r.get(0)?,
                    config: r.get(1)?,
                    destination: r.get(2)?,
                })
            },
        )
        .optional()?)
}

fn write(tx: &Transaction<'_>, id: i64, value: Option<&Profile>) -> Result<()> {
    match value {
        Some(p) => {
            tx.execute(
                "INSERT INTO export_profile (id, name, config, destination) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name, config = excluded.config,
                    destination = excluded.destination",
                params![id, p.name, p.config, p.destination],
            )?;
        }
        None => {
            tx.execute("DELETE FROM export_profile WHERE id = ?1", [id])?;
        }
    }
    Ok(())
}

fn to_json(p: Option<&Profile>) -> Option<String> {
    p.and_then(|p| serde_json::to_string(p).ok())
}

/// Grava a mudança e a ação no histórico, na mesma transação.
fn change(
    conn: &mut Connection,
    id: i64,
    old: Option<&Profile>,
    new: Option<&Profile>,
    key: &str,
    now: i64,
) -> Result<ActionSummary> {
    let name = new.or(old).map(|p| p.name.clone()).unwrap_or_default();
    let args = serde_json::json!({ "name": name }).to_string();
    let tx = conn.transaction()?;
    write(&tx, id, new)?;
    let action = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Config,
            origin: &Origin::User,
            description_key: key,
            description_args_json: Some(&args),
            screen: Some("export"),
            at_unix: now,
        },
        &[Change {
            entity: Entity::Config,
            entity_id: id,
            field: FIELD.into(),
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

/// Salva a configuração atual como um perfil novo. Devolve o id e a ação.
pub fn create(
    conn: &mut Connection,
    name: &str,
    config: &str,
    destination: &str,
    now: i64,
) -> Result<(i64, ActionSummary)> {
    check_config(config)?;
    let mut p = Profile {
        id: 0,
        name: clean_name(name)?,
        config: config.to_owned(),
        destination: destination.trim().to_owned(),
    };
    // Id novo, nunca reaproveitado (um "refazer" antigo pode recriar o anterior).
    let id: i64 = conn.query_row(
        "SELECT max(coalesce((SELECT max(id) FROM export_profile), 0),
                    coalesce((SELECT max(entity_id) FROM change_log
                              WHERE entity = 'config' AND field = 'export_profile'), 0)) + 1",
        [],
        |r| r.get(0),
    )?;
    p.id = id;
    let a = change(conn, id, None, Some(&p), "history-profile-create", now)?;
    Ok((id, a))
}

/// O que muda num perfil (`None` = mantém).
#[derive(Debug, Default, Clone, Deserialize)]
pub struct ProfilePatch {
    pub name: Option<String>,
    pub config: Option<String>,
    pub destination: Option<String>,
}

/// Renomeia e/ou regrava a configuração. `None` se nada mudou ou o perfil não existe.
pub fn update(
    conn: &mut Connection,
    id: i64,
    patch: &ProfilePatch,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let Some(old) = get(conn, id)? else {
        return Ok(None);
    };
    let mut new = old.clone();
    if let Some(n) = &patch.name {
        new.name = clean_name(n)?;
    }
    if let Some(c) = &patch.config {
        check_config(c)?;
        c.clone_into(&mut new.config);
    }
    if let Some(d) = &patch.destination {
        d.trim().clone_into(&mut new.destination);
    }
    if new == old {
        return Ok(None);
    }
    let key = if new.config == old.config && new.destination == old.destination {
        "history-profile-rename"
    } else {
        "history-profile-update"
    };
    change(conn, id, Some(&old), Some(&new), key, now).map(Some)
}

/// Apaga o perfil (nenhum arquivo é tocado).
pub fn delete(conn: &mut Connection, id: i64, now: i64) -> Result<Option<ActionSummary>> {
    let Some(old) = get(conn, id)? else {
        return Ok(None);
    };
    change(conn, id, Some(&old), None, "history-profile-delete", now).map(Some)
}

/// Desfazer/refazer de uma mudança de perfil (chamado por [`crate::edit`]).
pub(crate) fn replay_change(
    tx: &Transaction<'_>,
    id: i64,
    old: Option<&str>,
    new: Option<&str>,
    back: bool,
) -> Result<()> {
    let target = if back { old } else { new };
    let p: Option<Profile> = target.and_then(|v| serde_json::from_str(v).ok());
    write(tx, id, p.as_ref())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::edit::{redo, undo};

    const XDJ: &str = r#"{"folders":[{"kind":"genre"}],"name":[{"kind":"title"}]}"#;
    const FLAT: &str = r#"{"folders":[],"name":[{"kind":"title"}]}"#;

    #[test]
    fn create_rename_update_delete_with_undo() {
        let mut conn = crate::open_in_memory().unwrap();
        let (id, _) = create(&mut conn, " Pendrive XDJ ", XDJ, "E:\\", 1).unwrap();
        let l = list(&conn).unwrap();
        assert_eq!(
            (l[0].id, l[0].name.as_str(), l[0].destination.as_str()),
            (id, "Pendrive XDJ", "E:\\")
        );

        let same = ProfilePatch {
            name: Some("Pendrive XDJ".into()),
            ..Default::default()
        };
        assert!(update(&mut conn, id, &same, 2).unwrap().is_none());
        let rename = ProfilePatch {
            name: Some("XDJ".into()),
            ..Default::default()
        };
        let a = update(&mut conn, id, &rename, 3).unwrap().unwrap();
        assert_eq!(a.description_key, "history-profile-rename");
        let flat = ProfilePatch {
            config: Some(FLAT.into()),
            ..Default::default()
        };
        let a = update(&mut conn, id, &flat, 4).unwrap().unwrap();
        assert_eq!(a.description_key, "history-profile-update");

        delete(&mut conn, id, 5).unwrap().unwrap();
        assert_eq!(list(&conn).unwrap(), vec![]);
        undo(&mut conn, 6).unwrap().unwrap();
        assert_eq!(list(&conn).unwrap()[0].config, FLAT);
        undo(&mut conn, 7).unwrap().unwrap();
        undo(&mut conn, 8).unwrap().unwrap();
        let p = &list(&conn).unwrap()[0];
        assert_eq!((p.name.as_str(), p.config.as_str()), ("Pendrive XDJ", XDJ));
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
    fn rejects_bad_names_and_configs() {
        let mut conn = crate::open_in_memory().unwrap();
        assert!(create(&mut conn, " ", XDJ, "", 1).is_err());
        assert!(create(&mut conn, "x", "não é json", "", 1).is_err());
        assert!(create(&mut conn, "x", r#"{"folders":[]}"#, "", 1).is_err());
        assert_eq!(list(&conn).unwrap(), vec![]);
    }
}
