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
//! | `genre`  | `parent`   | id da família antes / depois (`NULL` = sem família) |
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

/// O que sai de [`remove_into_tx`], para o chamador compor a ação do histórico.
struct Removed {
    snap: Snapshot,
    dest: Option<Snapshot>,
    tracks: Vec<TrackId>,
    changes: Vec<Change>,
}

/// Move as faixas de `from` para `to` (ou para "sem gênero") e exclui `from`, dentro de uma
/// transação aberta. Com `keep_alias`, o nome de `from` e seus apelidos viram apelidos de `to`,
/// então o próximo escaneamento já cai no gênero certo (mesclar). Excluir não guarda apelido.
/// Os estilos de `from` (se for uma família) ficam sem família, e isso entra nas alterações.
fn remove_into_tx(
    tx: &Transaction<'_>,
    from: GenreId,
    to: Option<GenreId>,
    keep_alias: bool,
    now: i64,
) -> Result<Removed> {
    if to == Some(from) {
        return Err(invalid("genre", &from.0.to_string()));
    }
    let snap = snapshot(tx, from)?;
    let dest = to.map(|g| snapshot(tx, g)).transpose()?;
    let tracks = track_ids(tx, from)?;

    let mut changes = Vec::new();
    for &t in &tracks {
        write_field(
            tx,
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

    // Os estilos da família excluída viram gêneros comuns (e voltam ao desfazer).
    let children: Vec<i64> = {
        let mut stmt = tx.prepare("SELECT id FROM genre WHERE parent_id = ?1 ORDER BY id")?;
        stmt.query_map([from.0], |r| r.get(0))?
            .collect::<Result<_, _>>()?
    };
    for c in children {
        tx.execute("UPDATE genre SET parent_id = NULL WHERE id = ?1", [c])?;
        changes.push(change(GenreId(c), "parent", Some(from.0.to_string()), None));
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
            add_alias(tx, GenreId(d.id), &a, &mut changes)?;
        }
        add_alias(tx, GenreId(d.id), &snap.name, &mut changes)?;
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
    Ok(Removed {
        snap,
        dest,
        tracks,
        changes,
    })
}

/// [`remove_into_tx`] como uma ação própria do histórico.
fn remove_into(
    conn: &mut Connection,
    from: GenreId,
    to: Option<GenreId>,
    keep_alias: bool,
    origin: &Origin,
    now: i64,
) -> Result<ActionSummary> {
    let tx = conn.transaction()?;
    let Removed {
        snap,
        dest,
        tracks,
        changes,
    } = remove_into_tx(&tx, from, to, keep_alias, now)?;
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

/// Valida a ligação estilo → família: só dois níveis, e uma família não vira estilo de outra.
fn check_family_link(tx: &Transaction<'_>, style: GenreId, family: GenreId) -> Result<()> {
    if style == family {
        return Err(invalid("parent", &family.0.to_string()));
    }
    let family_snap = snapshot(tx, family)?;
    let has_children: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM genre WHERE parent_id = ?1)",
        [style.0],
        |r| r.get(0),
    )?;
    if family_snap.parent_id.is_some() || has_children {
        return Err(invalid("parent", &family.0.to_string()));
    }
    Ok(())
}

/// Põe um gênero dentro de uma família (ou o tira de lá, com `None`). Os nomes e as faixas não
/// mudam: só a organização.
pub fn set_parent(
    conn: &mut Connection,
    id: GenreId,
    parent: Option<GenreId>,
    origin: &Origin,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let tx = conn.transaction()?;
    let snap = snapshot(&tx, id)?;
    if snap.parent_id == parent.map(|p| p.0) {
        return Ok(None);
    }
    if let Some(p) = parent {
        check_family_link(&tx, id, p)?;
    }
    tx.execute(
        "UPDATE genre SET parent_id = ?1 WHERE id = ?2",
        params![parent.map(|p| p.0), id.0],
    )?;
    let into = match parent {
        Some(p) => snapshot(&tx, p)?.name,
        None => String::new(),
    };
    let (key, a) = if parent.is_some() {
        (
            "history-genre-parent",
            args(&[("name", &snap.name), ("family", &into)]),
        )
    } else {
        ("history-genre-unparent", args(&[("name", &snap.name)]))
    };
    let summary = finish(
        &tx,
        Op {
            key,
            args: a,
            changes: vec![change(
                id,
                "parent",
                snap.parent_id.map(|p| p.to_string()),
                parent.map(|p| p.0.to_string()),
            )],
            origin,
            now,
        },
        Vec::new(),
    )?;
    tx.commit()?;
    Ok(Some(summary))
}

/// Onde a família vai ficar: um gênero que já existe ou um novo.
#[derive(Debug, Clone, Copy)]
pub enum FamilyTarget<'a> {
    Existing(GenreId),
    New {
        name: &'a str,
        color: Option<&'a str>,
    },
}

/// Agrupa gêneros numa família, numa só ação do histórico: cria a família se for nova, mescla os
/// `duplicates` nela (as faixas deles passam a ser dela, e os nomes viram apelidos) e põe os
/// `styles` dentro. Devolve o id da família.
pub fn group_family(
    conn: &mut Connection,
    target: &FamilyTarget<'_>,
    styles: &[GenreId],
    duplicates: &[GenreId],
    origin: &Origin,
    now: i64,
) -> Result<(GenreId, ActionSummary)> {
    let tx = conn.transaction()?;
    let mut changes = Vec::new();
    let family = match target {
        FamilyTarget::Existing(id) => *id,
        FamilyTarget::New { name, color } => {
            let name = name.trim();
            let color = color.unwrap_or(DEFAULT_COLOR);
            if name.is_empty() {
                return Err(invalid("name", name));
            }
            if !valid_color(color) {
                return Err(invalid("color", color));
            }
            if name_taken(&tx, name, None)? {
                return Err(invalid("name", name));
            }
            tx.execute(
                "INSERT INTO genre (name, color, sort_order)
                 VALUES (?1, ?2, (SELECT coalesce(max(sort_order), 0) + 1 FROM genre))",
                params![name, color],
            )?;
            let id = GenreId(tx.last_insert_rowid());
            changes.push(change(
                id,
                "exists",
                None,
                Some(to_json(&snapshot(&tx, id)?)),
            ));
            id
        }
    };
    let family_name = snapshot(&tx, family)?.name;
    let mut tracks = Vec::new();
    for &d in duplicates {
        if d == family || styles.contains(&d) {
            return Err(invalid("duplicate", &d.0.to_string()));
        }
        let r = remove_into_tx(&tx, d, Some(family), true, now)?;
        changes.extend(r.changes);
        tracks.extend(r.tracks);
    }
    for &s in styles {
        let old = snapshot(&tx, s)?.parent_id;
        if old == Some(family.0) {
            continue;
        }
        check_family_link(&tx, s, family)?;
        tx.execute(
            "UPDATE genre SET parent_id = ?1 WHERE id = ?2",
            params![family.0, s.0],
        )?;
        changes.push(change(
            s,
            "parent",
            old.map(|p| p.to_string()),
            Some(family.0.to_string()),
        ));
    }
    if changes.is_empty() {
        return Err(invalid("styles", ""));
    }
    let count = styles.len().to_string();
    let summary = finish(
        &tx,
        Op {
            key: "history-genre-group",
            args: args(&[("family", &family_name), ("count", &count)]),
            changes,
            origin,
            now,
        },
        tracks,
    )?;
    tx.commit()?;
    Ok((family, summary))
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

/// Gêneros que não servem para nada hoje: sem nenhuma faixa, que não são favoritos e não têm
/// estilos. Excluir os estilos pode deixar uma família vazia sem filhos, e ela entra na rodada
/// seguinte.
fn empty_genres(tx: &Transaction<'_>) -> Result<Vec<GenreId>> {
    let mut stmt = tx.prepare(
        "SELECT g.id FROM genre g
         WHERE g.favorite = 0
           AND NOT EXISTS (SELECT 1 FROM track t WHERE t.genre_id = g.id)
           AND NOT EXISTS (SELECT 1 FROM genre c WHERE c.parent_id = g.id)
         ORDER BY g.id",
    )?;
    let ids = stmt
        .query_map([], |r| Ok(GenreId(r.get(0)?)))?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

/// Exclui, numa só ação do histórico, os gêneros sem nenhuma faixa que não são favoritos. Um
/// favorito fica mesmo vazio, e uma família só sai se todos os estilos dela também saírem.
/// Devolve quantos foram excluídos (e a ação), ou `None` se não havia nenhum.
pub fn delete_empty(
    conn: &mut Connection,
    origin: &Origin,
    now: i64,
) -> Result<Option<(usize, ActionSummary)>> {
    let tx = conn.transaction()?;
    let mut changes = Vec::new();
    let mut count = 0;
    loop {
        let ids = empty_genres(&tx)?;
        if ids.is_empty() {
            break;
        }
        for id in ids {
            changes.extend(remove_into_tx(&tx, id, None, false, now)?.changes);
            count += 1;
        }
    }
    if count == 0 {
        return Ok(None);
    }
    let n = count.to_string();
    let summary = finish(
        &tx,
        Op {
            key: "history-genre-delete-empty",
            args: args(&[("count", &n)]),
            changes,
            origin,
            now,
        },
        Vec::new(),
    )?;
    tx.commit()?;
    Ok(Some((count, summary)))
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
        "parent" => {
            let parent = target.and_then(|p| p.parse::<i64>().ok());
            tx.execute(
                "UPDATE genre SET parent_id = ?1 WHERE id = ?2",
                params![parent, id],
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
    fn group_family_links_styles_filters_by_family_and_undoes_in_one_step() {
        let mut conn = seed();
        let (th, h) = (gid(&conn, "Tech House"), gid(&conn, "House"));
        let before = counts(&conn);

        // "House" vira a família e "Tech House" um estilo dela.
        let (fam, a) = group_family(
            &mut conn,
            &FamilyTarget::Existing(h),
            &[th],
            &[],
            &Origin::User,
            1,
        )
        .unwrap();
        assert_eq!(fam, h);
        assert_eq!(a.description_key, "history-genre-group");
        let parent_of = |c: &Connection, id: GenreId| -> Option<i64> {
            c.query_row("SELECT parent_id FROM genre WHERE id = ?1", [id.0], |r| {
                r.get(0)
            })
            .unwrap()
        };
        assert_eq!(parent_of(&conn, th), Some(h.0));
        // Filtrar pela família traz as faixas dos estilos (spec §11.1).
        let rows = list_tracks(
            &conn,
            &TrackQuery {
                genre: Some(h),
                ..TrackQuery::default()
            },
        )
        .unwrap();
        assert_eq!(rows.rows.len(), 3);

        undo(&mut conn, 2).unwrap().unwrap();
        assert_eq!(parent_of(&conn, th), None);
        assert_eq!(counts(&conn), before);
        redo(&mut conn, 3).unwrap().unwrap();
        assert_eq!(parent_of(&conn, th), Some(h.0));
    }

    #[test]
    fn group_into_a_new_family_merges_the_duplicate_and_undoes_everything() {
        let mut conn = seed();
        let (th, h) = (gid(&conn, "Tech House"), gid(&conn, "House"));
        let before = counts(&conn);
        let (fam, _) = group_family(
            &mut conn,
            &FamilyTarget::New {
                name: "Eletrônica",
                color: None,
            },
            &[th],
            &[h],
            &Origin::User,
            1,
        )
        .unwrap();
        // As faixas de "House" passaram para a nova família; "Tech House" é estilo dela.
        let g = genres_with_counts(&conn).unwrap();
        let family = g.iter().find(|x| x.id == fam).unwrap();
        assert_eq!(family.tracks, 1);
        assert!(g.iter().all(|x| x.id != h));
        assert_eq!(g.iter().find(|x| x.id == th).unwrap().parent, Some(fam));

        undo(&mut conn, 2).unwrap().unwrap();
        assert_eq!(counts(&conn), before);
        assert!(
            genres_with_counts(&conn)
                .unwrap()
                .iter()
                .all(|x| x.id != fam && x.parent.is_none())
        );
    }

    #[test]
    fn families_have_only_two_levels() {
        let mut conn = seed();
        let (th, h) = (gid(&conn, "Tech House"), gid(&conn, "House"));
        let (x, _) = create(&mut conn, "Deep", None, &Origin::User, 1).unwrap();
        set_parent(&mut conn, th, Some(h), &Origin::User, 2)
            .unwrap()
            .unwrap();
        // Quem tem estilos não vira estilo, e um estilo não vira família.
        assert!(set_parent(&mut conn, h, Some(x), &Origin::User, 3).is_err());
        assert!(set_parent(&mut conn, x, Some(th), &Origin::User, 3).is_err());
        assert!(set_parent(&mut conn, h, Some(h), &Origin::User, 3).is_err());
        // Repetir não faz nada; tirar da família volta ao normal e desfaz.
        assert!(
            set_parent(&mut conn, th, Some(h), &Origin::User, 4)
                .unwrap()
                .is_none()
        );
        set_parent(&mut conn, th, None, &Origin::User, 5)
            .unwrap()
            .unwrap();
        undo(&mut conn, 6).unwrap().unwrap();
        let g = genres_with_counts(&conn).unwrap();
        assert_eq!(g.iter().find(|x| x.id == th).unwrap().parent, Some(h));
    }

    #[test]
    fn deleting_a_family_frees_its_styles_and_undo_links_them_back() {
        let mut conn = seed();
        let (th, h) = (gid(&conn, "Tech House"), gid(&conn, "House"));
        set_parent(&mut conn, th, Some(h), &Origin::User, 1)
            .unwrap()
            .unwrap();
        delete(&mut conn, h, None, &Origin::User, 2).unwrap();
        let g = genres_with_counts(&conn).unwrap();
        assert_eq!(g.iter().find(|x| x.id == th).unwrap().parent, None);
        undo(&mut conn, 3).unwrap().unwrap();
        let g = genres_with_counts(&conn).unwrap();
        assert_eq!(g.iter().find(|x| x.id == th).unwrap().parent, Some(h));
    }

    #[test]
    fn tracks_left_on_the_family_wait_in_the_refine_queue() {
        let mut conn = seed();
        let (th, h) = (gid(&conn, "Tech House"), gid(&conn, "House"));
        assert_eq!(
            crate::genre_state::refine_ids(&conn, None).unwrap().len(),
            0
        );
        set_parent(&mut conn, th, Some(h), &Origin::User, 1)
            .unwrap()
            .unwrap();
        // Só a faixa "c" tem o gênero da família; as de "Tech House" já têm estilo.
        let waiting = crate::genre_state::refine_ids(&conn, None).unwrap();
        assert_eq!(waiting.len(), 1);
        assert_eq!(
            crate::genre_state::refine_ids(&conn, Some(h)).unwrap(),
            waiting
        );
        assert_eq!(
            crate::genre_state::refine_ids(&conn, Some(th))
                .unwrap()
                .len(),
            0
        );
    }

    #[test]
    fn deleting_empty_genres_keeps_favorites_and_families_with_tracks_in_one_undo() {
        let mut conn = seed();
        // Vazios: um solto, um favorito, uma família só de estilos vazios e outra com um estilo usado.
        let (solto, fav) = (gid(&conn, "Solto"), gid(&conn, "Favorito"));
        set_favorite(&mut conn, fav, true, &Origin::User, 1)
            .unwrap()
            .unwrap();
        let (fam_vazia, e1, e2) = (gid(&conn, "Vazia"), gid(&conn, "E1"), gid(&conn, "E2"));
        for e in [e1, e2] {
            set_parent(&mut conn, e, Some(fam_vazia), &Origin::User, 2)
                .unwrap()
                .unwrap();
        }
        let (th, h) = (gid(&conn, "Tech House"), gid(&conn, "House"));
        let vazio_em_familia_usada = gid(&conn, "Vazio");
        set_parent(&mut conn, th, Some(h), &Origin::User, 3)
            .unwrap()
            .unwrap();
        set_parent(&mut conn, vazio_em_familia_usada, Some(h), &Origin::User, 4)
            .unwrap()
            .unwrap();

        let (n, a) = delete_empty(&mut conn, &Origin::User, 5).unwrap().unwrap();
        assert_eq!(a.description_key, "history-genre-delete-empty");
        // Solto, E1, E2, a família Vazia e o "Vazio": 5. O favorito e os que têm faixa ficam.
        assert_eq!(n, 5);
        let left: Vec<String> = counts(&conn).into_iter().map(|(n, _)| n).collect();
        assert_eq!(left, ["Favorito", "House", "Tech House"]);
        assert!(delete_empty(&mut conn, &Origin::User, 6).unwrap().is_none());

        // Uma só ação: um desfazer traz tudo de volta, com as famílias.
        undo(&mut conn, 7).unwrap().unwrap();
        let g = genres_with_counts(&conn).unwrap();
        assert_eq!(g.len(), 8);
        assert_eq!(
            g.iter().find(|x| x.id == e1).unwrap().parent,
            Some(fam_vazia)
        );
        assert!(g.iter().any(|x| x.id == solto));
        redo(&mut conn, 8).unwrap().unwrap();
        assert_eq!(genres_with_counts(&conn).unwrap().len(), 3);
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
