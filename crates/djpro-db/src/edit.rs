//! Edição de metadados com histórico (spec §4.4, §10.2–10.3).
//!
//! Toda edição vira **uma ação** no histórico, com uma alteração por faixa e campo, na mesma
//! transação. Desfazer aplica os valores antigos; refazer, os novos. Refazer só é possível
//! enquanto nenhuma ação nova foi registrada depois do desfazer (pilha clássica).
//!
//! As edições ficam no banco com `dirty = 1` até serem gravadas nos arquivos (spec §10.6).

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::{ActionId, TrackId},
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::{
    Error, Result,
    genre_state::{self, GenreState},
    library::genre_get_or_create,
};

/// Campos editáveis de uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    Title,
    Artist,
    Album,
    Version,
    Genre,
    Rating,
    Bpm,
    Key,
    Year,
    Comment,
    /// "Para revisar/remover" (Garimpo): `1` marcada, vazio/`0` não. Não vai para as tags.
    Review,
    /// Capa: id da imagem (`djpro_db::artwork`); vazio remove a capa.
    Artwork,
    /// Energia 1–10 (módulo de energia). Dado do DJPro: não vai para as tags.
    Energy,
    /// Loudness integrado em LUFS (módulo de loudness). Não vai para as tags.
    Lufs,
}

impl Field {
    pub const ALL: [Self; 14] = [
        Self::Title,
        Self::Artist,
        Self::Album,
        Self::Version,
        Self::Genre,
        Self::Rating,
        Self::Bpm,
        Self::Key,
        Self::Year,
        Self::Comment,
        Self::Review,
        Self::Artwork,
        Self::Energy,
        Self::Lufs,
    ];

    /// Nome estável (histórico, IPC, i18n `field-<chave>`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Version => "version",
            Self::Genre => "genre",
            Self::Rating => "rating",
            Self::Bpm => "bpm",
            Self::Key => "key",
            Self::Year => "year",
            Self::Comment => "comment",
            Self::Review => "review",
            Self::Artwork => "artwork",
            Self::Energy => "energy",
            Self::Lufs => "lufs",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == k)
    }

    /// Expressão SQL que lê o valor atual como texto (gênero pelo nome).
    fn read_sql(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Version => "version",
            Self::Genre => "(SELECT name FROM genre WHERE id = track.genre_id)",
            Self::Rating => "CAST(rating AS TEXT)",
            Self::Bpm => "bpm",
            Self::Key => "musical_key",
            Self::Year => "CAST(year AS TEXT)",
            Self::Comment => "comment",
            Self::Review => "CAST(review AS TEXT)",
            Self::Artwork => "CAST(artwork_id AS TEXT)",
            Self::Energy => "CAST(energy AS TEXT)",
            Self::Lufs => "CAST(lufs AS TEXT)",
        }
    }
}

/// Uma alteração pedida pela UI: campo + novo valor (texto; `None` apaga).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Edit {
    pub field: Field,
    pub value: Option<String>,
}

/// Normaliza e valida o valor. Texto vazio vira `None`.
fn normalize(field: Field, value: Option<&str>) -> Result<Option<String>> {
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(match field {
            Field::Rating | Field::Review => Some("0".into()),
            _ => None,
        });
    };
    let invalid = || Error::Invalid {
        field: field.key(),
        value: v.to_owned(),
    };
    Ok(Some(match field {
        Field::Rating => {
            let n: u8 = v.parse().map_err(|_| invalid())?;
            if n > 5 {
                return Err(invalid());
            }
            n.to_string()
        }
        Field::Review => match v {
            "0" | "1" => v.to_owned(),
            _ => return Err(invalid()),
        },
        Field::Bpm => {
            let n: f64 = v.replace(',', ".").parse().map_err(|_| invalid())?;
            if !(40.0..=300.0).contains(&n) {
                return Err(invalid());
            }
            format!("{n:.2}")
        }
        Field::Artwork => {
            let n: i64 = v.parse().map_err(|_| invalid())?;
            if n <= 0 {
                return Err(invalid());
            }
            n.to_string()
        }
        Field::Energy => {
            let n: u8 = v.parse().map_err(|_| invalid())?;
            if !(1..=10).contains(&n) {
                return Err(invalid());
            }
            n.to_string()
        }
        Field::Lufs => {
            let n: f64 = v.replace(',', ".").parse().map_err(|_| invalid())?;
            if !(-70.0..=0.0).contains(&n) {
                return Err(invalid());
            }
            format!("{n:.1}")
        }
        Field::Year => {
            let n: i32 = v.parse().map_err(|_| invalid())?;
            if !(1900..=2100).contains(&n) {
                return Err(invalid());
            }
            n.to_string()
        }
        _ => v.to_owned(),
    }))
}

/// Grava um valor (já normalizado) no campo da faixa.
pub(crate) fn write_field(
    tx: &Transaction<'_>,
    id: TrackId,
    field: Field,
    value: Option<&str>,
    now: i64,
) -> Result<()> {
    let sql = match field {
        Field::Genre => {
            let gid = value
                .map(|name| genre_get_or_create(tx, name))
                .transpose()?;
            tx.execute(
                "UPDATE track SET genre_id = ?1, dirty = 1, updated_at = ?2 WHERE id = ?3",
                params![gid.map(|g| g.0), now, id.0],
            )?;
            return Ok(());
        }
        Field::Title => "title",
        Field::Artist => "artist",
        Field::Album => "album",
        Field::Version => "version",
        Field::Rating => "rating",
        Field::Bpm => "bpm",
        Field::Key => "musical_key",
        Field::Year => "year",
        Field::Comment => "comment",
        Field::Artwork => {
            // `artwork_edited` diz à gravação de tags que as imagens do arquivo devem mudar.
            let art: Option<i64> = value.and_then(|v| v.parse().ok());
            tx.execute(
                "UPDATE track SET artwork_id = ?1, artwork_edited = 1, dirty = 1, updated_at = ?2
                 WHERE id = ?3",
                params![art, now, id.0],
            )?;
            return Ok(());
        }
        Field::Energy | Field::Lufs => {
            // Dados de análise do DJPro: não vão para as tags, então não ficam pendentes.
            let col = if field == Field::Energy {
                "energy"
            } else {
                "lufs"
            };
            tx.execute(
                &format!("UPDATE track SET {col} = ?1, updated_at = ?2 WHERE id = ?3"),
                params![value, now, id.0],
            )?;
            return Ok(());
        }
        Field::Review => {
            // Só marca a faixa na lista: não é metadado do arquivo, então não fica pendente.
            tx.execute(
                "UPDATE track SET review = ?1, updated_at = ?2 WHERE id = ?3",
                params![value == Some("1"), now, id.0],
            )?;
            return Ok(());
        }
    };
    tx.execute(
        &format!("UPDATE track SET {sql} = ?1, dirty = 1, updated_at = ?2 WHERE id = ?3"),
        params![value, now, id.0],
    )?;
    Ok(())
}

fn read_field(tx: &Transaction<'_>, id: TrackId, field: Field) -> Result<Option<String>> {
    let v: Option<Option<String>> = tx
        .query_row(
            &format!("SELECT {} FROM track WHERE id = ?1", field.read_sql()),
            [id.0],
            |r| {
                // BPM é REAL: formata como os valores novos para comparar texto com texto.
                if field == Field::Bpm {
                    Ok(r.get::<_, Option<f64>>(0)?.map(|n| format!("{n:.2}")))
                } else {
                    r.get(0)
                }
            },
        )
        .optional()?;
    Ok(v.flatten())
}

/// Resumo de uma ação, para a notificação "Desfeito: …" e o painel de histórico.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ActionSummary {
    pub id: ActionId,
    pub description_key: String,
    pub args_json: Option<String>,
    pub tracks: Vec<TrackId>,
}

/// Aplica as mesmas edições em todas as faixas, registrando uma ação. Campos que já têm o valor
/// pedido são ignorados; se nada mudar, nenhuma ação é criada (`Ok(None)`).
pub fn apply(
    conn: &mut Connection,
    ids: &[TrackId],
    edits: &[Edit],
    origin: &Origin,
    screen: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let items: Vec<(TrackId, Vec<Edit>)> = ids.iter().map(|&id| (id, edits.to_vec())).collect();
    apply_each(conn, &items, "history-edit", origin, screen, now)
}

/// Como [`apply`], mas com edições próprias para cada faixa (ex.: extrair do nome do arquivo,
/// em que cada faixa recebe valores diferentes). Tudo vira **uma** ação, desfeita de uma vez.
pub fn apply_each(
    conn: &mut Connection,
    items: &[(TrackId, Vec<Edit>)],
    description_key: &str,
    origin: &Origin,
    screen: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    apply_each_with_state(conn, items, description_key, origin, screen, now, None)
}

/// Como [`apply_each`], mas dizendo em que estado fica o gênero escolhido (spec §11.2.2). Sem
/// `genre_state`, vale o da origem ([`GenreState::for_origin`]): o DJ confirma ao escolher; uma
/// sugestão aceita em lote fica "sem revisão"; integrações deixam como "do arquivo".
///
/// Trocar um gênero por outro **confirmado** também guarda o antigo como "não é este"
/// (evidência negativa), para o módulo não voltar a sugeri-lo para a mesma faixa.
pub fn apply_each_with_state(
    conn: &mut Connection,
    items: &[(TrackId, Vec<Edit>)],
    description_key: &str,
    origin: &Origin,
    screen: Option<&str>,
    now: i64,
    genre_state: Option<GenreState>,
) -> Result<Option<ActionSummary>> {
    let target_state = genre_state.unwrap_or_else(|| GenreState::for_origin(origin));
    let mut normalized_items = Vec::with_capacity(items.len());
    let mut fields: Vec<Field> = Vec::new();
    for (id, edits) in items {
        let mut normalized = Vec::with_capacity(edits.len());
        for e in edits {
            normalized.push((e.field, normalize(e.field, e.value.as_deref())?));
            if !fields.contains(&e.field) {
                fields.push(e.field);
            }
        }
        normalized_items.push((*id, normalized));
    }

    let tx = conn.transaction()?;
    let mut changes = Vec::new();
    // Gêneros trocados pelo DJ: viram evidência negativa depois que a ação ganha um id.
    let mut rejects: Vec<(TrackId, String)> = Vec::new();
    for (id, normalized) in &normalized_items {
        for (field, new) in normalized {
            let old = read_field(&tx, *id, *field)?;
            // Gênero compara sem caixa: "house" e "House" são o mesmo gênero.
            let same = if *field == Field::Genre {
                old.as_deref().map(str::to_lowercase) == new.as_deref().map(str::to_lowercase)
            } else {
                old == *new
            };
            if same {
                continue;
            }
            write_field(&tx, *id, *field, new.as_deref(), now)?;
            changes.push(Change {
                entity: Entity::Track,
                entity_id: id.0,
                field: field.key().to_owned(),
                old_value: old.clone(),
                new_value: new.clone(),
            });
            if *field == Field::Genre {
                if new.is_some() {
                    let before = genre_state::read(&tx, *id)?;
                    if before != target_state {
                        genre_state::write(&tx, *id, target_state)?;
                        changes.push(genre_state::change(*id, before, target_state));
                    }
                }
                if let (Some(previous), true) = (old, target_state == GenreState::Confirmed) {
                    rejects.push((*id, previous));
                }
            }
        }
    }
    if changes.is_empty() {
        return Ok(None);
    }
    let mut touched: Vec<TrackId> = changes.iter().map(|c| TrackId(c.entity_id)).collect();
    touched.dedup();
    let args = format!(
        "{{\"count\":{},\"fields\":[{}]}}",
        touched.len(),
        fields
            .iter()
            .map(|f| format!("\"{}\"", f.key()))
            .collect::<Vec<_>>()
            .join(",")
    );
    let id = crate::history::record_in(
        &tx,
        &crate::history::NewAction {
            kind: ActionKind::Metadata,
            origin,
            description_key,
            description_args_json: Some(&args),
            screen,
            at_unix: now,
        },
        &changes,
    )?;
    for (track, name) in &rejects {
        genre_state::add_reject(&tx, *track, name, id)?;
    }
    tx.commit()?;
    Ok(Some(ActionSummary {
        id,
        description_key: description_key.to_owned(),
        args_json: Some(args),
        tracks: touched,
    }))
}

/// Tipo da próxima ação a desfazer (`redo = false`) ou refazer.
pub fn next_kind(conn: &Connection, redo: bool) -> Result<Option<String>> {
    let sql = if redo {
        "SELECT kind FROM history_action
         WHERE undone_at IS NOT NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist')
           AND id > coalesce((SELECT max(id) FROM history_action
                              WHERE undone_at IS NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist')), 0)
         ORDER BY undone_at DESC, id ASC LIMIT 1"
    } else {
        "SELECT kind FROM history_action
         WHERE undone_at IS NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist')
         ORDER BY id DESC LIMIT 1"
    };
    Ok(conn.query_row(sql, [], |r| r.get(0)).optional()?)
}

/// Operações em arquivos precisam do sistema de arquivos (lixeira): quem desfaz é o app, que
/// usa `djpro_db::duplicates`. Esta função só impede de reaplicá-las sem mexer nos arquivos.
fn refuse_file_op(tx: &Transaction<'_>, redo: bool) -> Result<()> {
    if next_kind(tx, redo)?.as_deref() == Some("file_op") {
        return Err(Error::Invalid {
            field: "history",
            value: "file_op".into(),
        });
    }
    Ok(())
}

/// Desfaz a ação mais recente ainda ativa. `Ok(None)` se não há o que desfazer.
pub fn undo(conn: &mut Connection, now: i64) -> Result<Option<ActionSummary>> {
    let tx = conn.transaction()?;
    refuse_file_op(&tx, false)?;
    let target: Option<(i64, String, Option<String>)> = tx
        .query_row(
            "SELECT id, description_key, description_args_json FROM history_action
             WHERE undone_at IS NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist') ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((id, key, args)) = target else {
        return Ok(None);
    };
    let tracks = replay(&tx, id, true, now)?;
    tx.execute(
        "UPDATE history_action SET undone_at = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(Some(ActionSummary {
        id: ActionId(id),
        description_key: key,
        args_json: args,
        tracks,
    }))
}

/// Refaz a última ação desfeita, se nenhuma ação nova foi registrada depois dela.
pub fn redo(conn: &mut Connection, now: i64) -> Result<Option<ActionSummary>> {
    let tx = conn.transaction()?;
    refuse_file_op(&tx, true)?;
    let target: Option<(i64, String, Option<String>)> = tx
        .query_row(
            "SELECT id, description_key, description_args_json FROM history_action
             WHERE undone_at IS NOT NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist')
               AND id > coalesce((SELECT max(id) FROM history_action WHERE undone_at IS NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist')), 0)
             ORDER BY undone_at DESC, id ASC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((id, key, args)) = target else {
        return Ok(None);
    };
    let tracks = replay(&tx, id, false, now)?;
    tx.execute(
        "UPDATE history_action SET undone_at = NULL WHERE id = ?1",
        [id],
    )?;
    tx.commit()?;
    Ok(Some(ActionSummary {
        id: ActionId(id),
        description_key: key,
        args_json: args,
        tracks,
    }))
}

type ChangeRow = (String, i64, String, Option<String>, Option<String>);

/// Reaplica as alterações de uma ação: valores antigos (`back = true`) ou novos.
/// Cobre faixas (campos de metadado) e gêneros (spec §11). Devolve as faixas a recarregar.
fn replay(tx: &Transaction<'_>, action: i64, back: bool, now: i64) -> Result<Vec<TrackId>> {
    let order = if back { "DESC" } else { "ASC" };
    let mut stmt = tx.prepare(&format!(
        "SELECT entity, entity_id, field, old_value, new_value FROM change_log
         WHERE action_id = ?1 AND entity IN ('track', 'genre', 'cue', 'config', 'playlist')
         ORDER BY id {order}"
    ))?;
    let rows: Vec<ChangeRow> = stmt
        .query_map([action], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut tracks = Vec::new();
    for (entity, id, field, old, new) in rows {
        if crate::relocate::replay_change(
            tx,
            &entity,
            id,
            &field,
            old.as_deref(),
            new.as_deref(),
            back,
            now,
        )? {
            // `status` e `location` mudam a faixa: avisa a UI.
            if entity == "track" {
                tracks.push(TrackId(id));
            }
            continue;
        }
        if entity == "track" && field == "beatgrid" {
            crate::cues::replay_beatgrid(tx, id, old.as_deref(), new.as_deref(), back)?;
            tracks.push(TrackId(id));
            continue;
        }
        if entity == "track" && field == crate::suggestions::REJECT_FIELD {
            crate::suggestions::replay_reject(tx, old.as_deref(), new.as_deref(), back)?;
            continue;
        }
        if entity == "track" && field == genre_state::FIELD {
            genre_state::replay_change(tx, id, old.as_deref(), new.as_deref(), back)?;
            tracks.push(TrackId(id));
            continue;
        }
        if entity == "config" && field == crate::export_profiles::FIELD {
            crate::export_profiles::replay_change(tx, id, old.as_deref(), new.as_deref(), back)?;
            continue;
        }
        if entity == "playlist" && field == crate::manual_playlists::FIELD {
            crate::manual_playlists::replay_change(tx, id, old.as_deref(), new.as_deref(), back)?;
            continue;
        }
        if entity == "playlist" {
            crate::playlists::replay_change(tx, id, old.as_deref(), new.as_deref(), back)?;
            continue;
        }
        if entity == "cue" {
            tracks.extend(crate::cues::replay_change(
                tx,
                id,
                old.as_deref(),
                new.as_deref(),
                back,
            )?);
            continue;
        }
        if entity == "genre" {
            tracks.extend(crate::genres::replay_change(
                tx,
                id,
                &field,
                old.as_deref(),
                new.as_deref(),
                back,
                now,
            )?);
            continue;
        }
        let Some(f) = Field::from_key(&field) else {
            continue;
        };
        let value = if back { old } else { new };
        write_field(tx, TrackId(id), f, value.as_deref(), now)?;
        tracks.push(TrackId(id));
    }
    tracks.sort_unstable();
    tracks.dedup();
    Ok(tracks)
}

/// Há algo para desfazer/refazer? (estado dos botões e atalhos)
pub fn can_undo_redo(conn: &Connection) -> Result<(bool, bool)> {
    let undo: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM history_action WHERE undone_at IS NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist'))",
        [],
        |r| r.get(0),
    )?;
    let redo: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM history_action WHERE undone_at IS NOT NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist')
            AND id > coalesce((SELECT max(id) FROM history_action WHERE undone_at IS NULL AND kind IN ('metadata', 'genre', 'file_op', 'cue', 'config', 'playlist')), 0))",
        [],
        |r| r.get(0),
    )?;
    Ok((undo, redo))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        library::{ScannedTrack, ensure_source, upsert_scanned},
        query::{TrackQuery, list_tracks, tracks_by_ids},
    };

    fn seed() -> (Connection, Vec<TrackId>) {
        let mut conn = crate::open_in_memory().unwrap();
        let src = ensure_source(&conn, "/m", 0).unwrap();
        let tx = conn.transaction().unwrap();
        let mk = |rel: &str, title: &str| ScannedTrack {
            rel_path: rel.into(),
            quick_hash: rel.into(),
            format: "wav".into(),
            title: Some(title.into()),
            genre: Some("House".into()),
            ..Default::default()
        };
        upsert_scanned(&tx, src, &[mk("a.wav", "A"), mk("b.wav", "B")], 0).unwrap();
        tx.commit().unwrap();
        let ids = list_tracks(&conn, &TrackQuery::default())
            .unwrap()
            .rows
            .iter()
            .map(|r| r.id)
            .collect();
        (conn, ids)
    }

    fn edit(field: Field, v: &str) -> Edit {
        Edit {
            field,
            value: Some(v.into()),
        }
    }

    #[test]
    fn review_mark_is_undoable_and_does_not_make_the_track_pending() {
        let (mut conn, ids) = seed();
        let mark = [Edit {
            field: Field::Review,
            value: Some("1".into()),
        }];
        apply(
            &mut conn,
            &ids[..1],
            &mark,
            &Origin::Garimpo,
            Some("garimpo"),
            5,
        )
        .unwrap()
        .unwrap();

        let q = TrackQuery {
            view: crate::query::View::Review,
            ..TrackQuery::default()
        };
        let rows = list_tracks(&conn, &q).unwrap().rows;
        assert_eq!(rows.len(), 1);
        assert!(
            rows[0].review && !rows[0].dirty,
            "marcar não deixa a faixa pendente de gravação"
        );
        assert!(
            apply(&mut conn, &ids[..1], &mark, &Origin::Garimpo, None, 6)
                .unwrap()
                .is_none(),
            "já marcada"
        );
        assert!(
            apply(
                &mut conn,
                &ids,
                &[Edit {
                    field: Field::Review,
                    value: Some("2".into())
                }],
                &Origin::User,
                None,
                7
            )
            .is_err()
        );

        undo(&mut conn, 8).unwrap().unwrap();
        assert_eq!(list_tracks(&conn, &q).unwrap().rows.len(), 0);
        redo(&mut conn, 9).unwrap().unwrap();
        assert_eq!(list_tracks(&conn, &q).unwrap().rows.len(), 1);
        // Tirar da lista = valor vazio.
        apply(
            &mut conn,
            &ids[..1],
            &[Edit {
                field: Field::Review,
                value: None,
            }],
            &Origin::User,
            None,
            10,
        )
        .unwrap()
        .unwrap();
        assert_eq!(list_tracks(&conn, &q).unwrap().rows.len(), 0);
    }

    #[test]
    fn energy_and_lufs_are_validated_undoable_and_not_pending() {
        let (mut conn, ids) = seed();
        let a = apply(
            &mut conn,
            &ids[..1],
            &[edit(Field::Energy, "7"), edit(Field::Lufs, "-8,46")],
            &Origin::Module("energy".into()),
            None,
            5,
        )
        .unwrap()
        .unwrap();
        assert_eq!(a.tracks, ids[..1]);
        let row = tracks_by_ids(&conn, &ids[..1]).unwrap().remove(0);
        assert_eq!((row.energy, row.lufs), (Some(7), Some(-8.5)));
        assert!(!row.dirty, "análise não vai para as tags");
        for (f, v) in [
            (Field::Energy, "0"),
            (Field::Energy, "11"),
            (Field::Lufs, "3"),
        ] {
            assert!(apply(&mut conn, &ids, &[edit(f, v)], &Origin::User, None, 6).is_err());
        }
        undo(&mut conn, 7).unwrap().unwrap();
        let row = tracks_by_ids(&conn, &ids[..1]).unwrap().remove(0);
        assert_eq!((row.energy, row.lufs), (None, None));
    }

    #[test]
    fn apply_each_gives_each_track_its_own_values_as_one_action() {
        let (mut conn, ids) = seed();
        let items = vec![
            (
                ids[0],
                vec![Edit {
                    field: Field::Artist,
                    value: Some("Fisher".into()),
                }],
            ),
            (
                ids[1],
                vec![Edit {
                    field: Field::Artist,
                    value: Some("Mochakk".into()),
                }],
            ),
        ];
        let a = apply_each(
            &mut conn,
            &items,
            "history-filename",
            &Origin::User,
            None,
            5,
        )
        .unwrap()
        .unwrap();
        assert_eq!(a.description_key, "history-filename");
        assert_eq!(a.tracks.len(), 2);
        let artists = |c: &Connection| -> Vec<Option<String>> {
            tracks_by_ids(c, &ids)
                .unwrap()
                .into_iter()
                .map(|r| r.artist)
                .collect()
        };
        assert_eq!(
            artists(&conn),
            vec![Some("Fisher".into()), Some("Mochakk".into())]
        );

        // Um único desfazer reverte as duas faixas.
        undo(&mut conn, 6).unwrap().unwrap();
        assert_eq!(artists(&conn), vec![None, None]);
    }
    #[test]
    fn batch_edit_undo_redo() {
        let (mut conn, ids) = seed();
        let user = Origin::User;
        let a = apply(
            &mut conn,
            &ids,
            &[edit(Field::Genre, "Tech House"), edit(Field::Rating, "4")],
            &user,
            None,
            10,
        )
        .unwrap()
        .unwrap();
        assert_eq!(a.tracks.len(), 2);
        let rows = tracks_by_ids(&conn, &ids).unwrap();
        assert!(
            rows.iter()
                .all(|r| r.genre.as_deref() == Some("Tech House") && r.rating == 4 && r.dirty)
        );

        // Histórico por faixa registra antes → depois.
        let h = crate::history::for_entity(&conn, Entity::Track, ids[0].0).unwrap();
        let g = h.iter().find(|e| e.field == "genre").unwrap();
        assert_eq!(
            (g.old_value.as_deref(), g.new_value.as_deref()),
            (Some("House"), Some("Tech House"))
        );

        assert_eq!(can_undo_redo(&conn).unwrap(), (true, false));
        undo(&mut conn, 11).unwrap().unwrap();
        let rows = tracks_by_ids(&conn, &ids).unwrap();
        assert!(
            rows.iter()
                .all(|r| r.genre.as_deref() == Some("House") && r.rating == 0)
        );
        assert_eq!(can_undo_redo(&conn).unwrap(), (false, true));

        redo(&mut conn, 12).unwrap().unwrap();
        let rows = tracks_by_ids(&conn, &ids).unwrap();
        assert!(
            rows.iter()
                .all(|r| r.genre.as_deref() == Some("Tech House") && r.rating == 4)
        );
    }

    #[test]
    fn new_action_clears_redo() {
        let (mut conn, ids) = seed();
        let user = Origin::User;
        apply(
            &mut conn,
            &ids[..1],
            &[edit(Field::Title, "X")],
            &user,
            None,
            1,
        )
        .unwrap();
        undo(&mut conn, 2).unwrap();
        apply(
            &mut conn,
            &ids[..1],
            &[edit(Field::Artist, "Y")],
            &user,
            None,
            3,
        )
        .unwrap();
        assert!(redo(&mut conn, 4).unwrap().is_none());
    }

    #[test]
    fn multiple_undos_redo_in_order() {
        let (mut conn, ids) = seed();
        let user = Origin::User;
        let one = &ids[..1];
        apply(&mut conn, one, &[edit(Field::Title, "1")], &user, None, 1).unwrap();
        apply(&mut conn, one, &[edit(Field::Title, "2")], &user, None, 2).unwrap();
        undo(&mut conn, 3).unwrap();
        undo(&mut conn, 3).unwrap();
        let title = |c: &Connection| tracks_by_ids(c, one).unwrap()[0].title.clone();
        assert_eq!(title(&conn).as_deref(), Some("A"));
        redo(&mut conn, 4).unwrap();
        assert_eq!(title(&conn).as_deref(), Some("1"));
        redo(&mut conn, 5).unwrap();
        assert_eq!(title(&conn).as_deref(), Some("2"));
    }

    #[test]
    fn no_op_and_validation() {
        let (mut conn, ids) = seed();
        let user = Origin::User;
        assert!(
            apply(
                &mut conn,
                &ids,
                &[edit(Field::Genre, "House")],
                &user,
                None,
                1
            )
            .unwrap()
            .is_none()
        );
        assert!(matches!(
            apply(&mut conn, &ids, &[edit(Field::Rating, "9")], &user, None, 1),
            Err(Error::Invalid {
                field: "rating",
                ..
            })
        ));
        assert!(matches!(
            apply(&mut conn, &ids, &[edit(Field::Bpm, "abc")], &user, None, 1),
            Err(Error::Invalid { field: "bpm", .. })
        ));
        let a = apply(
            &mut conn,
            &ids[..1],
            &[edit(Field::Bpm, "125,5")],
            &user,
            None,
            1,
        )
        .unwrap();
        assert!(a.is_some());
        assert_eq!(tracks_by_ids(&conn, &ids[..1]).unwrap()[0].bpm, Some(125.5));
        // Apagar texto com campo vazio.
        apply(
            &mut conn,
            &ids[..1],
            &[Edit {
                field: Field::Title,
                value: Some("  ".into()),
            }],
            &user,
            None,
            2,
        )
        .unwrap();
        assert_eq!(tracks_by_ids(&conn, &ids[..1]).unwrap()[0].title, None);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod ipc_contract {
    use super::*;

    #[test]
    fn field_names_match_ui() {
        for f in Field::ALL {
            let json = serde_json::to_string(&f).unwrap();
            assert_eq!(json, format!("\"{}\"", f.key()), "Field::{f:?}");
        }
        let e: Field = serde_json::from_str("\"genre\"").unwrap();
        assert_eq!(e, Field::Genre);
    }
}
