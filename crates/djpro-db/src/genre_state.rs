//! Confirmação do gênero (spec §11.2): quem disse que aquela faixa é daquele gênero.
//!
//! Só o gênero **confirmado** pelo DJ ensina o módulo de gênero. Os que vieram das tags dos
//! arquivos, de importações ou de sugestões aceitas em lote ficam como "não confirmados"
//! até o DJ dizer que estão certos.
//!
//! | Estado       | Como chega aqui                                      | Treina? |
//! |--------------|------------------------------------------------------|---------|
//! | `confirmed`  | DJ escolheu o gênero ou apertou "está certo"          | sim     |
//! | `file`       | veio da tag do arquivo / integração, sem confirmação  | não     |
//! | `unreviewed` | sugestão aceita em lote, sem ouvir a faixa            | não     |
//! | `doubtful`   | DJ marcou "errado" ou "amplo demais"                  | não     |
//!
//! Toda mudança de estado é uma ação do histórico (desfazível), com a alteração
//! `track.genre_state` no `change_log`.

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::TrackId,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{
    Error, Result,
    edit::ActionSummary,
    history::{NewAction, record_in},
};

/// Nome do campo no `change_log`.
pub const FIELD: &str = "genre_state";

/// Estado de confiança do gênero de uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GenreState {
    Confirmed,
    File,
    Unreviewed,
    Doubtful,
}

impl GenreState {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed",
            Self::File => "file",
            Self::Unreviewed => "unreviewed",
            Self::Doubtful => "doubtful",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::Confirmed,
            Self::File,
            Self::Unreviewed,
            Self::Doubtful,
        ]
        .into_iter()
        .find(|g| g.as_str() == s)
    }

    /// Só o gênero confirmado treina o módulo.
    #[must_use]
    pub fn trains(self) -> bool {
        self == Self::Confirmed
    }

    /// Estado de um gênero escolhido por esta origem: o DJ confirma ao escolher; sugestão de
    /// módulo aceita sem a faixa aberta fica "sem revisão"; integrações não confirmam nada.
    #[must_use]
    pub fn for_origin(origin: &Origin) -> Self {
        match origin {
            Origin::User | Origin::Garimpo => Self::Confirmed,
            Origin::Module(_) => Self::Unreviewed,
            Origin::Integration(_) | Origin::External => Self::File,
        }
    }
}

/// Estado atual do gênero da faixa (`file` se a faixa não existe).
pub(crate) fn read(conn: &Connection, id: TrackId) -> Result<GenreState> {
    let s: Option<String> = conn
        .query_row("SELECT genre_state FROM track WHERE id = ?1", [id.0], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(s.as_deref()
        .and_then(GenreState::parse)
        .unwrap_or(GenreState::File))
}

pub(crate) fn write(conn: &Connection, id: TrackId, state: GenreState) -> Result<()> {
    conn.execute(
        "UPDATE track SET genre_state = ?1 WHERE id = ?2",
        params![state.as_str(), id.0],
    )?;
    Ok(())
}

/// A alteração de estado, para o `change_log`.
pub(crate) fn change(id: TrackId, old: GenreState, new: GenreState) -> Change {
    Change {
        entity: Entity::Track,
        entity_id: id.0,
        field: FIELD.to_owned(),
        old_value: Some(old.as_str().to_owned()),
        new_value: Some(new.as_str().to_owned()),
    }
}

/// Guarda "este gênero não é o desta faixa" (evidência negativa), ligado à ação que o trocou.
pub(crate) fn add_reject(
    conn: &Connection,
    track: TrackId,
    genre_name: &str,
    action: djpro_core::ids::ActionId,
) -> Result<()> {
    conn.execute(
        "INSERT INTO genre_reject (track_id, genre_name, action_id) VALUES (?1, ?2, ?3)",
        params![track.0, genre_name, action.0],
    )?;
    Ok(())
}

/// Pares (faixa, gênero) que o DJ trocou por outro e que não devem ser sugeridos de volta.
/// Some quando a ação que os criou é desfeita.
pub fn rejected(conn: &Connection) -> Result<Vec<(TrackId, String)>> {
    let mut stmt = conn.prepare(
        "SELECT r.track_id, r.genre_name FROM genre_reject r
         JOIN history_action h ON h.id = r.action_id WHERE h.undone_at IS NULL",
    )?;
    let rows = stmt.query_map([], |r| Ok((TrackId(r.get(0)?), r.get::<_, String>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Muda o estado do gênero das faixas (só as que têm gênero e ainda não estão nele), numa ação
/// do histórico. `Ok(None)` se nada mudou.
pub fn set(
    conn: &mut Connection,
    ids: &[TrackId],
    target: GenreState,
    description_key: &str,
    origin: &Origin,
    screen: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let tx = conn.transaction()?;
    let mut changes = Vec::new();
    let mut touched = Vec::new();
    for &id in ids {
        let has_genre: bool = tx
            .query_row(
                "SELECT genre_id IS NOT NULL FROM track WHERE id = ?1",
                [id.0],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false);
        if !has_genre {
            continue;
        }
        let old = read(&tx, id)?;
        if old == target {
            continue;
        }
        write(&tx, id, target)?;
        changes.push(change(id, old, target));
        touched.push(id);
    }
    if changes.is_empty() {
        return Ok(None);
    }
    let args = format!("{{\"count\":{}}}", touched.len());
    let id = record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Genre,
            origin,
            description_key,
            description_args_json: Some(&args),
            screen,
            at_unix: now,
        },
        &changes,
    )?;
    tx.commit()?;
    Ok(Some(ActionSummary {
        id,
        description_key: description_key.to_owned(),
        args_json: Some(args),
        tracks: touched,
    }))
}

/// "Está certo": o gênero atual passa a ser confirmado e a treinar o módulo.
pub fn confirm(
    conn: &mut Connection,
    ids: &[TrackId],
    origin: &Origin,
    screen: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    set(
        conn,
        ids,
        GenreState::Confirmed,
        "history-genre-confirm",
        origin,
        screen,
        now,
    )
}

/// "Errado" ou "amplo demais": o gênero fica duvidoso e não treina até ser corrigido.
pub fn doubt(
    conn: &mut Connection,
    ids: &[TrackId],
    origin: &Origin,
    screen: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    set(
        conn,
        ids,
        GenreState::Doubtful,
        "history-genre-doubt",
        origin,
        screen,
        now,
    )
}

/// "Tirar esta faixa do treino": o gênero deixa de ser confirmado (volta a "do arquivo"), sem
/// mudar o gênero em si.
pub fn untrain(
    conn: &mut Connection,
    ids: &[TrackId],
    origin: &Origin,
    screen: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let confirmed: Vec<TrackId> = ids
        .iter()
        .copied()
        .filter(|&id| read(conn, id).is_ok_and(GenreState::trains))
        .collect();
    set(
        conn,
        &confirmed,
        GenreState::File,
        "history-genre-untrain",
        origin,
        screen,
        now,
    )
}

/// Faixas com este gênero confirmado pelo DJ.
pub fn confirmed_of_genre(
    conn: &Connection,
    genre: djpro_core::ids::GenreId,
) -> Result<Vec<TrackId>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM track WHERE genre_id = ?1 AND genre_state = 'confirmed' ORDER BY id",
    )?;
    let rows = stmt.query_map([genre.0], |r| Ok(TrackId(r.get(0)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// "Esquecer o treino deste gênero": todas as faixas confirmadas nele voltam a "do arquivo".
pub fn forget(
    conn: &mut Connection,
    genre: djpro_core::ids::GenreId,
    origin: &Origin,
    screen: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let ids = confirmed_of_genre(conn, genre)?;
    set(
        conn,
        &ids,
        GenreState::File,
        "history-genre-forget",
        origin,
        screen,
        now,
    )
}

/// Um gênero com as faixas por estado (painel do modelo e tela de revisão).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GenreTally {
    pub id: i64,
    pub name: String,
    pub color: String,
    /// Faixas com este gênero (fora ausentes e fontes excluídas).
    pub total: i64,
    /// Dessas, as confirmadas pelo DJ (as que treinam).
    pub confirmed: i64,
    /// Marcadas como duvidosas.
    pub doubtful: i64,
    /// Gênero favorito do DJ (os que ele mais usa e quer medir).
    pub favorite: bool,
    /// Família deste gênero, se for um estilo (spec §11.2.4, subgênero).
    pub parent: Option<i64>,
}

/// Faixas por gênero e estado, dos gêneros que têm ao menos uma faixa; os mais confirmados primeiro.
pub fn tally(conn: &Connection) -> Result<Vec<GenreTally>> {
    let mut stmt = conn.prepare(
        "SELECT g.id, g.name, g.color, count(*),
                coalesce(sum(t.genre_state = 'confirmed'), 0),
                coalesce(sum(t.genre_state = 'doubtful'), 0), g.favorite, g.parent_id
         FROM track t JOIN genre g ON g.id = t.genre_id
         WHERE t.status != 'missing'
           AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         GROUP BY g.id
         ORDER BY 5 DESC, 4 DESC, g.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(GenreTally {
            id: r.get(0)?,
            name: r.get(1)?,
            color: r.get(2)?,
            total: r.get(3)?,
            confirmed: r.get(4)?,
            doubtful: r.get(5)?,
            favorite: r.get(6)?,
            parent: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Faixas cujo gênero é uma família (tem estilos) e que ainda não têm estilo: a fila "Refinar".
pub fn refine_ids(
    conn: &Connection,
    family: Option<djpro_core::ids::GenreId>,
) -> Result<Vec<TrackId>> {
    let mut stmt = conn.prepare(
        "SELECT t.id FROM track t
         WHERE t.genre_id IN (SELECT DISTINCT parent_id FROM genre WHERE parent_id IS NOT NULL)
           AND (?1 IS NULL OR t.genre_id = ?1)
           AND t.status != 'missing'
           AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY t.id",
    )?;
    let rows = stmt.query_map([family.map(|g| g.0)], |r| Ok(TrackId(r.get(0)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Desfaz/refaz uma alteração de estado (`back` = valor antigo).
pub(crate) fn replay_change(
    conn: &Connection,
    id: i64,
    old: Option<&str>,
    new: Option<&str>,
    back: bool,
) -> Result<()> {
    let value = if back { old } else { new };
    let state = value
        .and_then(GenreState::parse)
        .ok_or_else(|| Error::Invalid {
            field: FIELD,
            value: value.unwrap_or_default().to_owned(),
        })?;
    write(conn, TrackId(id), state)
}

/// Quantas faixas têm gênero em cada estado: (confirmado, não confirmado, duvidoso).
pub fn counts(conn: &Connection) -> Result<(i64, i64, i64)> {
    Ok(conn.query_row(
        "SELECT coalesce(sum(genre_state = 'confirmed'), 0),
                coalesce(sum(genre_state IN ('file', 'unreviewed')), 0),
                coalesce(sum(genre_state = 'doubtful'), 0)
         FROM track
         WHERE genre_id IS NOT NULL AND status != 'missing'
           AND source_id NOT IN (SELECT id FROM source WHERE excluded = 1)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit::{self, Edit, Field, redo, undo},
        library::{ScannedTrack, ensure_source, stats, upsert_scanned},
        query::{TrackQuery, View, list_tracks, tracks_by_ids},
        suggestions,
    };

    fn seed() -> (Connection, Vec<TrackId>) {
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
                mk("a", Some("Eletrônica")),
                mk("b", Some("Funk")),
                mk("c", None),
            ],
            0,
        )
        .unwrap();
        tx.commit().unwrap();
        let ids = list_tracks(&conn, &TrackQuery::default())
            .unwrap()
            .rows
            .iter()
            .map(|r| r.id)
            .collect();
        (conn, ids)
    }

    fn state_of(conn: &Connection, id: TrackId) -> GenreState {
        tracks_by_ids(conn, &[id]).unwrap().remove(0).genre_state
    }

    fn genre(v: &str) -> Vec<Edit> {
        vec![Edit {
            field: Field::Genre,
            value: Some(v.into()),
        }]
    }

    #[test]
    fn tags_from_the_file_start_unconfirmed() {
        let (conn, ids) = seed();
        assert_eq!(state_of(&conn, ids[0]), GenreState::File);
        assert_eq!(counts(&conn).unwrap(), (0, 2, 0));
        assert_eq!(stats(&conn).unwrap().genre_unconfirmed, 2);
        let q = TrackQuery {
            view: View::GenreUnconfirmed,
            ..TrackQuery::default()
        };
        assert_eq!(list_tracks(&conn, &q).unwrap().rows.len(), 2);
    }

    #[test]
    fn state_follows_who_chose_the_genre() {
        let (mut conn, ids) = seed();
        // O DJ escolhe: confirmado.
        edit::apply(&mut conn, &ids[2..], &genre("Funk"), &Origin::User, None, 1).unwrap();
        assert_eq!(state_of(&conn, ids[2]), GenreState::Confirmed);
        // Sugestão de módulo aplicada em lote: sem revisão.
        edit::apply(
            &mut conn,
            &ids[..1],
            &genre("House"),
            &Origin::Module("genre".into()),
            None,
            2,
        )
        .unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::Unreviewed);
        // Integração não confirma nada.
        edit::apply(
            &mut conn,
            &ids[..1],
            &genre("Techno"),
            &Origin::Integration("rekordbox".into()),
            None,
            3,
        )
        .unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::File);
        // Um único desfazer volta o gênero e o estado.
        undo(&mut conn, 4).unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::Unreviewed);
        undo(&mut conn, 5).unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::File);
        redo(&mut conn, 6).unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::Unreviewed);
    }

    #[test]
    fn confirm_and_doubt_are_undoable_actions() {
        let (mut conn, ids) = seed();
        let a = confirm(&mut conn, &ids, &Origin::User, Some("library"), 1)
            .unwrap()
            .unwrap();
        assert_eq!(a.tracks, ids[..2], "a faixa sem gênero não conta");
        assert_eq!(state_of(&conn, ids[0]), GenreState::Confirmed);
        assert!(
            confirm(&mut conn, &ids, &Origin::User, None, 2)
                .unwrap()
                .is_none(),
            "já confirmadas"
        );
        assert_eq!(counts(&conn).unwrap(), (2, 0, 0));

        doubt(&mut conn, &ids[..1], &Origin::User, None, 3)
            .unwrap()
            .unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::Doubtful);
        assert_eq!(counts(&conn).unwrap(), (1, 0, 1));

        undo(&mut conn, 4).unwrap().unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::Confirmed);
        undo(&mut conn, 5).unwrap().unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::File);
        let h = crate::history::for_entity(&conn, Entity::Track, ids[0].0).unwrap();
        assert!(h.iter().any(|e| e.field == FIELD));
    }

    #[test]
    fn replacing_a_genre_remembers_the_old_one_until_undone() {
        let (mut conn, ids) = seed();
        edit::apply(&mut conn, &ids[..1], &genre("Funk"), &Origin::User, None, 1).unwrap();
        let r = rejected(&conn).unwrap();
        assert_eq!(r, vec![(ids[0], "Eletrônica".to_owned())]);

        undo(&mut conn, 2).unwrap().unwrap();
        assert!(
            rejected(&conn).unwrap().is_empty(),
            "desfeito: não rejeita mais"
        );
        redo(&mut conn, 3).unwrap().unwrap();
        assert_eq!(rejected(&conn).unwrap().len(), 1);

        // Troca em lote por módulo não é a palavra do DJ: não gera evidência negativa.
        edit::apply(
            &mut conn,
            &ids[1..2],
            &genre("Techno"),
            &Origin::Module("genre".into()),
            None,
            4,
        )
        .unwrap();
        assert_eq!(rejected(&conn).unwrap().len(), 1);
    }

    #[test]
    fn accepting_a_single_suggestion_can_confirm_the_genre() {
        let (mut conn, ids) = seed();
        let sug = |conn: &Connection, track: TrackId, value: &str| {
            conn.execute(
                "INSERT INTO suggestion (track_id, module_id, module_version, field, value_json,
                    confidence, state, created_at)
                 VALUES (?1, 'genre', 'v', 'genre', ?2, 0.9, 'pending', 0)",
                params![track.0, format!("\"{value}\"")],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let s1 = sug(&conn, ids[2], "Funk");
        suggestions::accept_with(&mut conn, &[s1], None, true, 1).unwrap();
        assert_eq!(state_of(&conn, ids[2]), GenreState::Confirmed);

        let s2 = sug(&conn, ids[0], "House");
        suggestions::accept(&mut conn, &[s2], None, 2).unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::Unreviewed);
    }

    #[test]
    fn timbre_candidates_carry_the_state_so_only_confirmed_trains() {
        let (mut conn, ids) = seed();
        confirm(&mut conn, &ids[..1], &Origin::User, None, 1).unwrap();
        let c = crate::timbre::candidates(&conn, "v").unwrap();
        let trains: Vec<bool> = c.iter().map(|x| x.genre_state.trains()).collect();
        assert_eq!(trains, [true, false, false]);
    }

    #[test]
    fn migration_backfills_from_the_history() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::configure(&conn).unwrap();
        crate::migrations().to_version(&mut conn, 7).unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |rel: &str| ScannedTrack {
            rel_path: rel.into(),
            quick_hash: rel.into(),
            format: "wav".into(),
            genre: Some("House".into()),
            ..Default::default()
        };
        upsert_scanned(&tx, src, &[mk("a"), mk("b"), mk("c"), mk("d")], 0).unwrap();
        tx.commit().unwrap();
        let log = |track: i64, origin: &str, undone: Option<i64>| {
            conn.execute(
                "INSERT INTO history_action (at, kind, description_key, origin, undone_at)
                 VALUES (1, 'metadata', 'history-edit', ?1, ?2)",
                params![origin, undone],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO change_log (action_id, entity, entity_id, field, old_value, new_value)
                 VALUES (?1, 'track', ?2, 'genre', 'x', 'House')",
                params![conn.last_insert_rowid(), track],
            )
            .unwrap();
        };
        log(1, "user", None); // confirmado
        log(2, "module:genre", None); // sem revisão
        log(3, "user", Some(9)); // desfeita: volta a valer o arquivo
        // faixa 4: nenhuma edição → do arquivo
        crate::migrations().to_latest(&mut conn).unwrap();
        let states: Vec<String> = conn
            .prepare("SELECT genre_state FROM track ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(states, ["confirmed", "unreviewed", "file", "file"]);
    }

    #[test]
    fn untrain_forget_and_tally() {
        let (mut conn, ids) = seed();
        confirm(&mut conn, &ids, &Origin::User, None, 1).unwrap();
        let t = tally(&conn).unwrap();
        assert_eq!(
            t.iter()
                .map(|g| (g.name.as_str(), g.total, g.confirmed))
                .collect::<Vec<_>>(),
            [("Eletrônica", 1, 1), ("Funk", 1, 1)]
        );

        let a = untrain(&mut conn, &ids, &Origin::User, None, 2)
            .unwrap()
            .unwrap();
        assert_eq!(a.description_key, "history-genre-untrain");
        assert_eq!(a.tracks.len(), 2);
        assert_eq!(state_of(&conn, ids[0]), GenreState::File);
        assert_eq!(
            tracks_by_ids(&conn, &ids[..1]).unwrap()[0].genre.as_deref(),
            Some("Eletrônica")
        );
        undo(&mut conn, 3).unwrap();
        assert_eq!(state_of(&conn, ids[0]), GenreState::Confirmed);

        let genre = tracks_by_ids(&conn, &ids[1..2]).unwrap()[0]
            .genre_id
            .unwrap();
        assert_eq!(confirmed_of_genre(&conn, genre).unwrap(), ids[1..2]);
        forget(&mut conn, genre, &Origin::User, None, 4)
            .unwrap()
            .unwrap();
        assert_eq!(state_of(&conn, ids[1]), GenreState::File);
        assert_eq!(
            state_of(&conn, ids[0]),
            GenreState::Confirmed,
            "só o gênero esquecido"
        );
        assert!(
            forget(&mut conn, genre, &Origin::User, None, 5)
                .unwrap()
                .is_none()
        );
    }
}
