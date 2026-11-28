//! Gerenciador de gêneros (spec §11): criar, renomear, cor, favorito, mesclar e excluir.
//!
//! Cada operação é **uma ação** do histórico (tipo `genre`), na mesma transação da mudança,
//! e entra na pilha de desfazer junto com as edições de metadados. As alterações guardam:
//!
//! | entidade | campo      | valores |
//! |----------|------------|---------|
//! | `genre`  | `name`, `color`, `favorite` | antes / depois |
//! | `genre`  | `alias`    | novo apelido em `new_value` (adicionado) ou em `old_value` (removido) |
//! | `genre`  | `exists`   | instantâneo JSON do gênero: em `new_value` = criado, em `old_value` = excluído |
//! | `track`  | `genre`    | nome antes / depois (as faixas movidas por uma mesclagem) |

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::{GenreId, TrackId},
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    edit::{ActionSummary, Field, write_field},
    history::{NewAction, record_in},
};

/// Cor padrão de um gênero novo.
pub const DEFAULT_COLOR: &str = "#8A90A0";

#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    id: i64,
    name: String,
    color: String,
    favorite: bool,
    sort_order: i64,
    parent_id: Option<i64>,
}

fn snapshot(tx: &Transaction<'_>, id: GenreId) -> Result<Snapshot> {
    tx.query_row(
        "SELECT id, name, color, favorite, sort_order, parent_id FROM genre WHERE id = ?1",
        [id.0],
        |r| {
            Ok(Snapshot {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                favorite: r.get(3)?,
                sort_order: r.get(4)?,
                parent_id: r.get(5)?,
            })
        },
    )
    .optional()?
    .ok_or(Error::Invalid {
        field: "genre",
        value: id.0.to_string(),
    })
}

fn to_json(s: &Snapshot) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn invalid(field: &'static str, value: &str) -> Error {
    Error::Invalid {
        field,
        value: value.to_owned(),
    }
}

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Nome de outro gênero (ou apelido) que colide com `name`, sem diferenciar maiúsculas.
fn name_taken(tx: &Transaction<'_>, name: &str, except: Option<GenreId>) -> Result<bool> {
    let found: Option<i64> = tx
        .query_row(
            "SELECT id FROM genre WHERE name = ?1 COLLATE NOCASE AND id != ?2
             UNION SELECT genre_id FROM genre_alias WHERE alias = ?1 COLLATE NOCASE
                   AND genre_id != ?2 LIMIT 1",
            params![name, except.map_or(-1, |g| g.0)],
            |r| r.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

struct Op<'a> {
    key: &'static str,
    args: String,
    changes: Vec<Change>,
    origin: &'a Origin,
    now: i64,
}

/// Registra a ação e devolve o resumo. `tracks` são as faixas afetadas, para a UI recarregar.
fn finish(tx: &Transaction<'_>, op: Op<'_>, tracks: Vec<TrackId>) -> Result<ActionSummary> {
    let id = record_in(
        tx,
        &NewAction {
            kind: ActionKind::Genre,
            origin: op.origin,
            description_key: op.key,
            description_args_json: Some(&op.args),
            screen: Some("genres"),
            at_unix: op.now,
        },
        &op.changes,
    )?;
    Ok(ActionSummary {
        id,
        description_key: op.key.to_owned(),
        args_json: Some(op.args),
        tracks,
    })
}

fn change(id: GenreId, field: &str, old: Option<String>, new: Option<String>) -> Change {
    Change {
        entity: Entity::Genre,
        entity_id: id.0,
        field: field.to_owned(),
        old_value: old,
        new_value: new,
    }
}

fn args(pairs: &[(&str, &str)]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), serde_json::Value::String((*v).to_owned())))
        .collect();
    serde_json::Value::Object(map).to_string()
}

fn track_ids(tx: &Transaction<'_>, genre: GenreId) -> Result<Vec<TrackId>> {
    let mut stmt = tx.prepare("SELECT id FROM track WHERE genre_id = ?1 ORDER BY id")?;
    let ids = stmt
        .query_map([genre.0], |r| Ok(TrackId(r.get(0)?)))?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

/// Cria um gênero. Falha se o nome já existe (como nome ou apelido).
pub fn create(
    conn: &mut Connection,
    name: &str,
    color: Option<&str>,
    origin: &Origin,
    now: i64,
) -> Result<(GenreId, ActionSummary)> {
    let name = name.trim();
    let color = color.unwrap_or(DEFAULT_COLOR);
    if name.is_empty() {
        return Err(invalid("name", name));
    }
    if !valid_color(color) {
        return Err(invalid("color", color));
    }
    let tx = conn.transaction()?;
    if name_taken(&tx, name, None)? {
        return Err(invalid("name", name));
    }
    tx.execute(
        "INSERT INTO genre (name, color, sort_order)
         VALUES (?1, ?2, (SELECT coalesce(max(sort_order), 0) + 1 FROM genre))",
        params![name, color],
    )?;
    let id = GenreId(tx.last_insert_rowid());
    let snap = to_json(&snapshot(&tx, id)?);
    let summary = finish(
        &tx,
        Op {
            key: "history-genre-create",
            args: args(&[("name", name)]),
            changes: vec![change(id, "exists", None, Some(snap))],
            origin,
            now,
        },
        Vec::new(),
    )?;
    tx.commit()?;
    Ok((id, summary))
}

/// Renomeia. As faixas do gênero ficam pendentes de gravação (o nome está nas tags).
pub fn rename(
    conn: &mut Connection,
    id: GenreId,
    new_name: &str,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return Err(invalid("name", new_name));
    }
    let tx = conn.transaction()?;
    let old = snapshot(&tx, id)?.name;
    if old == new_name {
        return Ok(None);
    }
    // Mudar só a caixa ("house" → "House") é permitido; colidir com outro gênero, não.
    if name_taken(&tx, new_name, Some(id))? {
        return Err(invalid("name", new_name));
    }
    tx.execute(
        "UPDATE genre SET name = ?1 WHERE id = ?2",
        params![new_name, id.0],
    )?;
    tx.execute(
        "UPDATE track SET dirty = 1, updated_at = ?2 WHERE genre_id = ?1",
        params![id.0, now],
    )?;
    let tracks = track_ids(&tx, id)?;
    let summary = finish(
        &tx,
        Op {
            key: "history-genre-rename",
            args: args(&[("from", &old), ("to", new_name)]),
            changes: vec![change(id, "name", Some(old.clone()), Some(new_name.into()))],
            origin,
            now,
        },
        tracks,
    )?;
    tx.commit()?;
    Ok(Some(summary))
}

/// Troca a cor (`#RRGGBB`).
pub fn set_color(
    conn: &mut Connection,
    id: GenreId,
    color: &str,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    if !valid_color(color) {
        return Err(invalid("color", color));
    }
    let tx = conn.transaction()?;
    let snap = snapshot(&tx, id)?;
    if snap.color.eq_ignore_ascii_case(color) {
        return Ok(None);
    }
    tx.execute(
        "UPDATE genre SET color = ?1 WHERE id = ?2",
        params![color, id.0],
    )?;
    let summary = finish(
        &tx,
        Op {
            key: "history-genre-color",
            args: args(&[("name", &snap.name)]),
            changes: vec![change(id, "color", Some(snap.color), Some(color.into()))],
            origin,
            now,
        },
        Vec::new(),
    )?;
    tx.commit()?;
    Ok(Some(summary))
}

/// Marca ou desmarca como favorito (aparece primeiro e ganha atalho no Garimpo).
pub fn set_favorite(
    conn: &mut Connection,
    id: GenreId,
    favorite: bool,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let tx = conn.transaction()?;
    let snap = snapshot(&tx, id)?;
    if snap.favorite == favorite {
        return Ok(None);
    }
    tx.execute(
        "UPDATE genre SET favorite = ?1 WHERE id = ?2",
        params![favorite, id.0],
    )?;
    let flag = |b: bool| Some(u8::from(b).to_string());
    let summary = finish(
        &tx,
        Op {
            key: "history-genre-favorite",
            args: args(&[("name", &snap.name)]),
            changes: vec![change(id, "favorite", flag(snap.favorite), flag(favorite))],
            origin,
            now,
        },
        Vec::new(),
    )?;
    tx.commit()?;
    Ok(Some(summary))
}

/// Move as faixas de `from` para `to` (ou para "sem gênero") e exclui `from`.
/// Com `keep_alias`, o nome de `from` e seus apelidos viram apelidos de `to`, então o
/// próximo escaneamento já cai no gênero certo (mesclar). Excluir não guarda apelido.
fn remove_into(
    conn: &mut Connection,
    from: GenreId,
    to: Option<GenreId>,
    keep_alias: bool,
    origin: &Origin,
    now: i64,
) -> Result<ActionSummary> {
    if to == Some(from) {
        return Err(invalid("genre", &from.0.to_string()));
    }
    let tx = conn.transaction()?;
    let snap = snapshot(&tx, from)?;
    let dest = to.map(|g| snapshot(&tx, g)).transpose()?;
    let tracks = track_ids(&tx, from)?;

    let mut changes = Vec::new();
    for &t in &tracks {
        write_field(
            &tx,
            t,
            Field::Genre,
            dest.as_ref().map(|d| d.name.as_str()),
            now,
        )?;
        changes.push(Change {
            entity: Entity::Track,
            entity_id: t.0,
            field: "genre".into(),
            old_value: Some(snap.name.clone()),
            new_value: dest.as_ref().map(|d| d.name.clone()),
        });
    }

    if let (true, Some(d)) = (keep_alias, &dest) {
        let aliases: Vec<String> = {
            let mut stmt = tx.prepare("SELECT alias FROM genre_alias WHERE genre_id = ?1")?;
            stmt.query_map([from.0], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        // O gênero excluído deixa de existir; seus apelidos se juntam ao nome dele.
        tx.execute("DELETE FROM genre_alias WHERE genre_id = ?1", [from.0])?;
        for a in aliases {
            changes.push(change(from, "alias", Some(a.clone()), None));
            add_alias(&tx, GenreId(d.id), &a, &mut changes)?;
        }
        add_alias(&tx, GenreId(d.id), &snap.name, &mut changes)?;
    } else {
        let mut stmt = tx.prepare("SELECT alias FROM genre_alias WHERE genre_id = ?1")?;
        let aliases: Vec<String> = stmt
            .query_map([from.0], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for a in aliases {
            changes.push(change(from, "alias", Some(a), None));
        }
    }

    changes.push(change(from, "exists", Some(to_json(&snap)), None));
    tx.execute("DELETE FROM genre WHERE id = ?1", [from.0])?;

    let (key, a) = match (&dest, keep_alias) {
        (Some(d), true) => (
            "history-genre-merge",
            args(&[("from", &snap.name), ("into", &d.name)]),
        ),
        (Some(d), false) => (
            "history-genre-delete-to",
            args(&[("name", &snap.name), ("into", &d.name)]),
        ),
        (None, _) => ("history-genre-delete", args(&[("name", &snap.name)])),
    };
    let summary = finish(
        &tx,
        Op {
            key,
            args: a,
            changes,
            origin,
            now,
        },
        tracks,
    )?;
    tx.commit()?;
    Ok(summary)
}

fn add_alias(
    tx: &Transaction<'_>,
    genre: GenreId,
    alias: &str,
    changes: &mut Vec<Change>,
) -> Result<()> {
    let n = tx.execute(
        "INSERT OR IGNORE INTO genre_alias (genre_id, alias) VALUES (?1, ?2)",
        params![genre.0, alias],
    )?;
    if n > 0 {
        changes.push(change(genre, "alias", None, Some(alias.to_owned())));
    }
    Ok(())
}

/// Mescla `from` em `into`: faixas e apelidos vão para `into` e `from` desaparece.
pub fn merge(
    conn: &mut Connection,
    from: GenreId,
    into: GenreId,
    origin: &Origin,
    now: i64,
) -> Result<ActionSummary> {
    remove_into(conn, from, Some(into), true, origin, now)
}

/// Exclui o gênero. As faixas vão para `destination` ou ficam sem gênero.
pub fn delete(
    conn: &mut Connection,
    id: GenreId,
    destination: Option<GenreId>,
    origin: &Origin,
    now: i64,
) -> Result<ActionSummary> {
    remove_into(conn, id, destination, false, origin, now)
}

/// Reaplica uma alteração de entidade `genre` ao desfazer (`back`) ou refazer.
/// Devolve as faixas que precisam ser recarregadas na UI.
pub(crate) fn replay_change(
    tx: &Transaction<'_>,
    id: i64,
    field: &str,
    old: Option<&str>,
    new: Option<&str>,
    back: bool,
    now: i64,
) -> Result<Vec<TrackId>> {
    let target = if back { old } else { new };
    let genre = GenreId(id);
    match field {
        "name" => {
            tx.execute(
                "UPDATE genre SET name = ?1 WHERE id = ?2",
                params![target, id],
            )?;
            tx.execute(
                "UPDATE track SET dirty = 1, updated_at = ?2 WHERE genre_id = ?1",
                params![id, now],
            )?;
            return track_ids(tx, genre);
        }
        "color" => {
            tx.execute(
                "UPDATE genre SET color = ?1 WHERE id = ?2",
                params![target, id],
            )?;
        }
        "favorite" => {
            tx.execute(
                "UPDATE genre SET favorite = ?1 WHERE id = ?2",
                params![target == Some("1"), id],
            )?;
        }
        "alias" => {
            // Presente depois da ação? Adiciona; senão remove (o texto está no lado que existe).
            if let Some(a) = target {
                tx.execute(
                    "INSERT OR IGNORE INTO genre_alias (genre_id, alias) VALUES (?1, ?2)",
                    params![id, a],
                )?;
            } else if let Some(a) = old.or(new) {
                tx.execute(
                    "DELETE FROM genre_alias WHERE genre_id = ?1 AND alias = ?2",
                    params![id, a],
                )?;
            }
        }
        "exists" => match target {
            Some(json) => {
                if let Ok(s) = serde_json::from_str::<Snapshot>(json) {
                    tx.execute(
                        "INSERT OR REPLACE INTO genre (id, name, color, favorite, sort_order, parent_id)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![s.id, s.name, s.color, s.favorite, s.sort_order, s.parent_id],
                    )?;
                }
            }
            None => {
                tx.execute("DELETE FROM genre WHERE id = ?1", [id])?;
            }
        },
        _ => {}
    }
    Ok(Vec::new())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit::{redo, undo},
        library::{ScannedTrack, ensure_source, genre_get_or_create, upsert_scanned},
        query::{TrackQuery, genres_with_counts, list_tracks},
    };

    fn seed() -> Connection {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |rel: &str, genre: Option<&str>| ScannedTrack {
            rel_path: rel.into(),
            quick_hash: rel.into(),
            format: "wav".into(),
            genre: genre.map(Into::into),
            ..Default::default()
        };
        upsert_scanned(
            &tx,
            src,
            &[
                mk("a", Some("Tech House")),
                mk("b", Some("Tech House")),
                mk("c", Some("House")),
                mk("d", None),
            ],
            0,
        )
        .unwrap();
        tx.commit().unwrap();
        conn
    }

    fn gid(conn: &Connection, name: &str) -> GenreId {
        genre_get_or_create(conn, name).unwrap()
    }

    fn counts(conn: &Connection) -> Vec<(String, i64)> {
        let mut v: Vec<_> = genres_with_counts(conn)
            .unwrap()
            .into_iter()
            .map(|g| (g.name, g.tracks))
            .collect();
        v.sort();
        v
    }

    fn genres_of(conn: &Connection) -> Vec<Option<String>> {
        list_tracks(
            conn,
            &TrackQuery {
                sort: crate::query::SortColumn::Title,
                ..TrackQuery::default()
            },
        )
        .unwrap()
        .rows
        .into_iter()
        .map(|r| r.genre)
        .collect()
    }

    #[test]
    fn create_rename_recolor_favorite_with_undo() {
        let mut conn = seed();
        let (id, a) = create(&mut conn, "Afro House", Some("#FF8800"), &Origin::User, 1).unwrap();
        assert_eq!(a.description_key, "history-genre-create");
        assert!(
            create(&mut conn, "afro house", None, &Origin::User, 2).is_err(),
            "nome duplicado"
        );
        assert!(
            create(&mut conn, "x", Some("laranja"), &Origin::User, 2).is_err(),
            "cor inválida"
        );

        rename(&mut conn, id, "Afro", &Origin::User, 3)
            .unwrap()
            .unwrap();
        set_color(&mut conn, id, "#00FF00", &Origin::User, 4)
            .unwrap()
            .unwrap();
        set_favorite(&mut conn, id, true, &Origin::User, 5)
            .unwrap()
            .unwrap();
        assert!(
            set_favorite(&mut conn, id, true, &Origin::User, 6)
                .unwrap()
                .is_none()
        );

        let g = genres_with_counts(&conn)
            .unwrap()
            .into_iter()
            .find(|g| g.id == id)
            .unwrap();
        assert_eq!(
            (g.name.as_str(), g.color.as_str(), g.favorite),
            ("Afro", "#00FF00", true)
        );

        // Desfaz tudo na ordem inversa, até o gênero sumir.
        for _ in 0..4 {
            undo(&mut conn, 10).unwrap().unwrap();
        }
        assert!(
            genres_with_counts(&conn)
                .unwrap()
                .iter()
                .all(|g| g.id != id)
        );
        // E refaz tudo.
        for _ in 0..4 {
            redo(&mut conn, 11).unwrap().unwrap();
        }
        let g = genres_with_counts(&conn)
            .unwrap()
            .into_iter()
            .find(|g| g.id == id)
            .unwrap();
        assert_eq!(
            (g.name.as_str(), g.color.as_str(), g.favorite),
            ("Afro", "#00FF00", true)
        );
    }

    #[test]
    fn rename_marks_tracks_pending_and_rejects_collisions() {
        let mut conn = seed();
        let th = gid(&conn, "Tech House");
        assert!(rename(&mut conn, th, "House", &Origin::User, 1).is_err());
        rename(&mut conn, th, "Tech-House", &Origin::User, 1)
            .unwrap()
            .unwrap();
        let dirty: i64 = conn
            .query_row("SELECT count(*) FROM track WHERE dirty = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(dirty, 2);
        // Só trocar a caixa é permitido.
        assert!(
            rename(&mut conn, th, "tech-house", &Origin::User, 2)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn merge_moves_tracks_keeps_alias_and_undoes_completely() {
        let mut conn = seed();
        let (th, h) = (gid(&conn, "Tech House"), gid(&conn, "House"));
        let before_counts = counts(&conn);
        let before_genres = genres_of(&conn);

        let a = merge(&mut conn, th, h, &Origin::User, 1).unwrap();
        assert_eq!(a.tracks.len(), 2);
        assert_eq!(counts(&conn), vec![("House".to_owned(), 3)]);
        // O nome antigo continua levando ao gênero certo em escaneamentos futuros.
        assert_eq!(genre_get_or_create(&conn, "tech house").unwrap(), h);

        undo(&mut conn, 2).unwrap().unwrap();
        assert_eq!(counts(&conn), before_counts);
        assert_eq!(genres_of(&conn), before_genres);
        assert_ne!(
            genre_get_or_create(&conn, "Tech House").unwrap(),
            h,
            "apelido removido"
        );

        redo(&mut conn, 3).unwrap().unwrap();
        assert_eq!(counts(&conn), vec![("House".to_owned(), 3)]);
    }

    #[test]
    fn delete_to_destination_or_none_and_undo() {
        let mut conn = seed();
        let (th, h) = (gid(&conn, "Tech House"), gid(&conn, "House"));
        delete(&mut conn, th, None, &Origin::User, 1).unwrap();
        assert_eq!(counts(&conn), vec![("House".to_owned(), 1)]);
        assert_eq!(genres_of(&conn).iter().filter(|g| g.is_none()).count(), 3);
        // Sem apelido: o nome excluído vira um gênero novo se aparecer de novo.
        undo(&mut conn, 2).unwrap().unwrap();
        assert_eq!(
            counts(&conn),
            vec![("House".to_owned(), 1), ("Tech House".to_owned(), 2)]
        );

        delete(&mut conn, th, Some(h), &Origin::User, 3).unwrap();
        assert_eq!(counts(&conn), vec![("House".to_owned(), 3)]);
        assert!(delete(&mut conn, h, Some(h), &Origin::User, 4).is_err());
    }

    #[test]
    fn genre_actions_share_the_undo_stack_with_edits() {
        let mut conn = seed();
        let h = gid(&conn, "House");
        set_favorite(&mut conn, h, true, &Origin::User, 1).unwrap();
        let undone = undo(&mut conn, 2).unwrap().unwrap();
        assert_eq!(undone.description_key, "history-genre-favorite");
        assert!(undo(&mut conn, 3).unwrap().is_none());
    }
}
