//! Sugestões dos módulos de automação (spec §13): guardar, listar e aceitar/recusar.
//!
//! Um módulo nunca escreve na faixa: ele deixa uma **sugestão com confiança**. Aceitar passa
//! pelo mesmo caminho de qualquer edição (`edit::apply_each`), então entra no histórico com a
//! origem `module:<id>` e pode ser desfeita com Ctrl+Z.

use std::path::PathBuf;

use djpro_core::{
    history::{ActionKind, Change, Entity, Origin},
    ids::TrackId,
};
use rusqlite::{Connection, params};
use serde::Serialize;

use crate::{
    Result,
    edit::{self, ActionSummary, Edit, Field},
    genre_state::GenreState,
    history::{self, NewAction},
};

/// Campo do `change_log` das recusas: o valor guardado é `{"id": <sugestão>, "state": <estado>}`.
pub const REJECT_FIELD: &str = "suggestion_state";

/// Faixas que o módulo ainda não analisou nesta versão (`skip_done`) ou todas as pedidas. Com `only_empty`, só as que não têm
/// valor no campo que o módulo produz (ex.: sem BPM).
pub fn to_analyze(
    conn: &Connection,
    module: &str,
    version: &str,
    only_empty: Option<Field>,
    ids: Option<&[TrackId]>,
    skip_done: bool,
) -> Result<Vec<(TrackId, PathBuf)>> {
    let empty = match only_empty {
        Some(Field::Bpm) => " AND t.bpm IS NULL",
        Some(Field::Key) => " AND t.musical_key IS NULL",
        Some(Field::Genre) => " AND t.genre_id IS NULL",
        Some(Field::Energy) => " AND t.energy IS NULL",
        Some(Field::Lufs) => " AND t.lufs IS NULL",
        _ => "",
    };
    let done = if skip_done {
        " AND NOT EXISTS (SELECT 1 FROM suggestion g WHERE g.track_id = t.id
                           AND g.module_id = ?1 AND g.module_version = ?2)"
    } else {
        " AND ?1 IS NOT NULL AND ?2 IS NOT NULL"
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT t.id, s.root_path, t.rel_path
         FROM track t JOIN source s ON s.id = t.source_id
         WHERE t.status = 'ok' AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1){empty}{done}
         ORDER BY t.id"
    ))?;
    let rows = stmt.query_map(params![module, version], |r| {
        let root: String = r.get(1)?;
        let rel: String = r.get(2)?;
        Ok((TrackId(r.get(0)?), std::path::Path::new(&root).join(rel)))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        if ids.is_none_or(|ids| ids.contains(&row.0)) {
            out.push(row);
        }
    }
    Ok(out)
}

/// Valores já recusados de um campo, por faixa (para o módulo não sugerir de novo).
pub fn rejected(conn: &Connection, module: &str, field: Field) -> Result<Vec<(TrackId, String)>> {
    let mut stmt = conn.prepare(
        "SELECT track_id, value_json FROM suggestion
         WHERE module_id = ?1 AND field = ?2 AND state = 'rejected'",
    )?;
    let rows = stmt.query_map(params![module, field.key()], |r| {
        Ok((TrackId(r.get(0)?), r.get::<_, String>(1)?))
    })?;
    Ok(rows
        .filter_map(std::result::Result::ok)
        .filter_map(|(t, v)| json_to_text(&v).map(|v| (t, v)))
        .collect())
}

/// Tira as sugestões pendentes de um módulo (antes de refazer todas).
pub fn clear_pending(conn: &Connection, module: &str) -> Result<usize> {
    Ok(conn.execute(
        "DELETE FROM suggestion WHERE module_id = ?1 AND state = 'pending'",
        [module],
    )?)
}

/// Tira a sugestão pendente de um campo só destas faixas (palpite que deixou de valer).
pub fn clear_pending_for(
    conn: &Connection,
    module: &str,
    field: Field,
    tracks: &[TrackId],
) -> Result<()> {
    let mut stmt = conn.prepare(
        "DELETE FROM suggestion WHERE track_id = ?1 AND module_id = ?2 AND field = ?3
           AND state = 'pending'",
    )?;
    for t in tracks {
        stmt.execute(params![t.0, module, field.key()])?;
    }
    Ok(())
}

/// Resultado de um módulo para uma faixa.
#[derive(Debug, Clone, PartialEq)]
pub struct NewSuggestion<'a> {
    pub module: &'a str,
    pub version: &'a str,
    pub field: Field,
    /// Valor em JSON (`125.5` ou `"8A"`).
    pub value_json: String,
    pub confidence: f32,
    pub alternatives_json: Option<String>,
}

/// Guarda a sugestão. Uma sugestão pendente antiga do mesmo módulo e campo é substituída;
/// as já aceitas ou recusadas ficam como registro.
pub fn save(conn: &Connection, track: TrackId, s: &NewSuggestion<'_>, now: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM suggestion WHERE track_id = ?1 AND module_id = ?2 AND field = ?3
           AND state = 'pending'",
        params![track.0, s.module, s.field.key()],
    )?;
    conn.execute(
        "INSERT INTO suggestion
            (track_id, module_id, module_version, field, value_json, confidence, alternatives_json,
             state, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8)",
        params![
            track.0,
            s.module,
            s.version,
            s.field.key(),
            s.value_json,
            f64::from(s.confidence),
            s.alternatives_json,
            now
        ],
    )?;
    Ok(())
}

/// Dado derivado de uma faixa (ex.: o primeiro tempo do beatgrid), guardado por módulo.
pub fn save_artifact(
    conn: &Connection,
    track: TrackId,
    module: &str,
    version: &str,
    kind: &str,
    blob: &[u8],
) -> Result<()> {
    conn.execute(
        "INSERT INTO analysis_artifact (track_id, module_id, module_version, kind, blob)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (track_id, module_id, kind) DO UPDATE SET
            module_version = excluded.module_version, blob = excluded.blob",
        params![track.0, module, version, kind, blob],
    )?;
    Ok(())
}

/// Dado derivado guardado por [`save_artifact`], se houver.
pub fn artifact(
    conn: &Connection,
    track: TrackId,
    module: &str,
    kind: &str,
) -> Result<Option<Vec<u8>>> {
    use rusqlite::OptionalExtension;
    Ok(conn
        .query_row(
            "SELECT blob FROM analysis_artifact WHERE track_id = ?1 AND module_id = ?2 AND kind = ?3",
            params![track.0, module, kind],
            |r| r.get(0),
        )
        .optional()?)
}

/// Versão do módulo que gerou o dado derivado (`user` = marcado à mão), se houver.
pub fn artifact_version(
    conn: &Connection,
    track: TrackId,
    module: &str,
    kind: &str,
) -> Result<Option<String>> {
    use rusqlite::OptionalExtension;
    Ok(conn
        .query_row(
            "SELECT module_version FROM analysis_artifact
             WHERE track_id = ?1 AND module_id = ?2 AND kind = ?3",
            params![track.0, module, kind],
            |r| r.get(0),
        )
        .optional()?)
}

/// Sugestão pendente, para a interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pending {
    pub id: i64,
    pub track_id: i64,
    pub module: String,
    pub field: String,
    pub value_json: String,
    pub confidence: f64,
    pub alternatives_json: Option<String>,
}

/// Sugestões pendentes de um campo, com confiança mínima e, se pedido, só destas faixas.
pub fn pending(
    conn: &Connection,
    field: Field,
    min_confidence: f64,
    ids: Option<&[TrackId]>,
) -> Result<Vec<Pending>> {
    let mut stmt = conn.prepare(
        "SELECT g.id, g.track_id, g.module_id, g.field, g.value_json, g.confidence,
            g.alternatives_json
         FROM suggestion g JOIN track t ON t.id = g.track_id
         WHERE g.state = 'pending' AND g.field = ?1 AND g.confidence >= ?2 AND t.status = 'ok'
           AND t.source_id NOT IN (SELECT id FROM source WHERE excluded = 1)
         ORDER BY g.track_id",
    )?;
    let rows = stmt.query_map(params![field.key(), min_confidence], |r| {
        Ok(Pending {
            id: r.get(0)?,
            track_id: r.get(1)?,
            module: r.get(2)?,
            field: r.get(3)?,
            value_json: r.get(4)?,
            confidence: r.get(5)?,
            alternatives_json: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        if ids.is_none_or(|ids| ids.contains(&TrackId(row.track_id))) {
            out.push(row);
        }
    }
    Ok(out)
}

/// `125.5` → `125.5`; `"8A"` → `8A`.
fn json_to_text(v: &str) -> Option<String> {
    match serde_json::from_str::<serde_json::Value>(v).ok()? {
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::String(s) => Some(s),
        _ => None,
    }
}

/// Aceita as sugestões (aplica o valor em cada faixa) numa única ação do histórico, com a
/// origem `module:<id>`. `value_override` troca o valor aplicado (ex.: aceitar o dobro do BPM
/// em vez do sugerido).
pub fn accept(
    conn: &mut Connection,
    suggestion_ids: &[i64],
    value_override: Option<&str>,
    now: i64,
) -> Result<Option<ActionSummary>> {
    accept_with(conn, suggestion_ids, value_override, false, now)
}

/// Como [`accept`]. `confirm` diz que o DJ olhou a faixa ao aceitar (ex.: no painel da faixa):
/// um gênero sugerido nasce **confirmado** e passa a treinar o módulo. Em lote (`false`), fica
/// "sem revisão" até ele confirmar (spec §11.2.2).
pub fn accept_with(
    conn: &mut Connection,
    suggestion_ids: &[i64],
    value_override: Option<&str>,
    confirm: bool,
    now: i64,
) -> Result<Option<ActionSummary>> {
    let mut items: Vec<(TrackId, Vec<Edit>)> = Vec::new();
    let mut used = Vec::new();
    let mut module = String::new();
    for &sid in suggestion_ids {
        let row: Option<(i64, String, String, String)> = conn
            .query_row(
                "SELECT track_id, field, value_json, module_id FROM suggestion
                 WHERE id = ?1 AND state = 'pending'",
                [sid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok();
        let Some((track, field, value, m)) = row else {
            continue;
        };
        let Some(field) = Field::from_key(&field) else {
            continue;
        };
        let text = value_override
            .map(str::to_owned)
            .or_else(|| json_to_text(&value));
        items.push((TrackId(track), vec![Edit { field, value: text }]));
        used.push(sid);
        module = m;
    }
    if items.is_empty() {
        return Ok(None);
    }
    let action = edit::apply_each_with_state(
        conn,
        &items,
        "history-suggestion",
        &Origin::Module(module),
        Some("library"),
        now,
        confirm.then_some(GenreState::Confirmed),
    )?;
    // Sugestão aceita é marcada mesmo se o valor já era o da faixa (nada a registrar).
    for sid in used {
        conn.execute(
            "UPDATE suggestion SET state = 'accepted' WHERE id = ?1",
            [sid],
        )?;
    }
    Ok(action)
}

/// Recusa as sugestões (não voltam a aparecer para esta versão do módulo).
pub fn reject(conn: &Connection, suggestion_ids: &[i64]) -> Result<()> {
    for sid in suggestion_ids {
        conn.execute(
            "UPDATE suggestion SET state = 'rejected' WHERE id = ?1 AND state = 'pending'",
            [sid],
        )?;
    }
    Ok(())
}

/// Recusa as sugestões pendentes numa única ação do histórico (desfazível): "Sugestões recusadas".
/// Só entram as que ainda estão pendentes; sem nenhuma, nada é registrado (`Ok(None)`).
pub fn reject_recorded(
    conn: &mut Connection,
    suggestion_ids: &[i64],
    now: i64,
) -> Result<Option<ActionSummary>> {
    let tx = conn.transaction()?;
    let mut changes = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut tracks: Vec<TrackId> = Vec::new();
    for &sid in suggestion_ids {
        let row: Option<(i64, String)> = tx
            .query_row(
                "SELECT track_id, field FROM suggestion WHERE id = ?1 AND state = 'pending'",
                [sid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        let Some((track, field)) = row else {
            continue;
        };
        tx.execute(
            "UPDATE suggestion SET state = 'rejected' WHERE id = ?1",
            [sid],
        )?;
        changes.push(Change {
            entity: Entity::Track,
            entity_id: track,
            field: REJECT_FIELD.to_owned(),
            old_value: Some(format!(r#"{{"id":{sid},"state":"pending"}}"#)),
            new_value: Some(format!(r#"{{"id":{sid},"state":"rejected"}}"#)),
        });
        if !fields.contains(&field) {
            fields.push(field);
        }
        if !tracks.contains(&TrackId(track)) {
            tracks.push(TrackId(track));
        }
    }
    if changes.is_empty() {
        return Ok(None);
    }
    let args = serde_json::json!({ "fields": fields, "count": tracks.len() }).to_string();
    let id = history::record_in(
        &tx,
        &NewAction {
            kind: ActionKind::Metadata,
            origin: &Origin::User,
            description_key: "history-suggestion-reject",
            description_args_json: Some(&args),
            screen: Some("library"),
            at_unix: now,
        },
        &changes,
    )?;
    tx.commit()?;
    Ok(Some(ActionSummary {
        id,
        description_key: "history-suggestion-reject".to_owned(),
        args_json: Some(args),
        tracks,
    }))
}

/// Desfaz (`back`) ou refaz uma recusa registrada por [`reject_recorded`].
pub(crate) fn replay_reject(
    conn: &Connection,
    old: Option<&str>,
    new: Option<&str>,
    back: bool,
) -> Result<()> {
    let text = if back { old } else { new };
    let Some(text) = text else {
        return Ok(());
    };
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| crate::Error::Invalid {
        field: REJECT_FIELD,
        value: text.to_owned(),
    })?;
    if let (Some(id), Some(state)) = (v["id"].as_i64(), v["state"].as_str())
        && matches!(state, "pending" | "rejected")
    {
        conn.execute(
            "UPDATE suggestion SET state = ?1 WHERE id = ?2",
            params![state, id],
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        edit::{redo, undo},
        library::{ScannedTrack, ensure_source, upsert_scanned},
        query::{TrackQuery, list_tracks},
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
            &[mk("a", None), mk("b", Some(100.0)), mk("c", None)],
            0,
        )
        .unwrap();
        tx.commit().unwrap();
        conn
    }

    #[test]
    fn reject_is_recorded_and_undoable() {
        let mut conn = seed();
        save(&conn, TrackId(1), &sug("125.5", 0.9), 1).unwrap();
        save(&conn, TrackId(3), &sug("128", 0.8), 1).unwrap();
        let ids: Vec<i64> = pending(&conn, Field::Bpm, 0.0, None)
            .unwrap()
            .iter()
            .map(|p| p.id)
            .collect();
        assert_ne!(ids.len(), 0);
        let a = reject_recorded(&mut conn, &ids, 10).unwrap().unwrap();
        assert_eq!(a.description_key, "history-suggestion-reject");
        assert_eq!(pending(&conn, Field::Bpm, 0.0, None).unwrap().len(), 0);
        // Recusar de novo não registra nada: já não estão pendentes.
        assert!(reject_recorded(&mut conn, &ids, 11).unwrap().is_none());
        undo(&mut conn, 12).unwrap().unwrap();
        assert_eq!(
            pending(&conn, Field::Bpm, 0.0, None).unwrap().len(),
            ids.len()
        );
        redo(&mut conn, 13).unwrap().unwrap();
        assert_eq!(pending(&conn, Field::Bpm, 0.0, None).unwrap().len(), 0);
    }

    fn sug(value: &str, confidence: f32) -> NewSuggestion<'static> {
        NewSuggestion {
            module: "bpm",
            version: "v1",
            field: Field::Bpm,
            value_json: value.into(),
            confidence,
            alternatives_json: None,
        }
    }

    fn bpms(conn: &Connection) -> Vec<Option<f64>> {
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
        .map(|r| r.bpm)
        .collect()
    }

    #[test]
    fn analysis_queue_skips_done_and_optionally_filled() {
        let conn = seed();
        assert_eq!(
            to_analyze(&conn, "bpm", "v1", None, None, true)
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            to_analyze(&conn, "bpm", "v1", Some(Field::Bpm), None, true)
                .unwrap()
                .len(),
            2
        );
        save(&conn, TrackId(1), &sug("125.5", 0.9), 1).unwrap();
        assert_eq!(
            to_analyze(&conn, "bpm", "v1", Some(Field::Bpm), None, true)
                .unwrap()
                .len(),
            1
        );
        // Versão nova do algoritmo: analisa de novo.
        assert_eq!(
            to_analyze(&conn, "bpm", "v2", Some(Field::Bpm), None, true)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            to_analyze(&conn, "bpm", "v1", None, Some(&[TrackId(3)]), true)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn accept_applies_with_module_origin_as_one_undoable_action() {
        let mut conn = seed();
        save(&conn, TrackId(1), &sug("125.5", 0.95), 1).unwrap();
        save(&conn, TrackId(3), &sug("128", 0.5), 1).unwrap();

        let hi = pending(&conn, Field::Bpm, 0.9, None).unwrap();
        assert_eq!(hi.len(), 1);
        assert_eq!(pending(&conn, Field::Bpm, 0.0, None).unwrap().len(), 2);

        let ids: Vec<i64> = hi.iter().map(|p| p.id).collect();
        let a = accept(&mut conn, &ids, None, 5).unwrap().unwrap();
        assert_eq!(a.description_key, "history-suggestion");
        assert_eq!(bpms(&conn), vec![Some(125.5), Some(100.0), None]);
        assert_eq!(
            pending(&conn, Field::Bpm, 0.0, None).unwrap().len(),
            1,
            "a aceita saiu da lista"
        );

        let origin: String = conn
            .query_row(
                "SELECT origin FROM history_action ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(origin, "module:bpm");

        undo(&mut conn, 6).unwrap().unwrap();
        assert_eq!(bpms(&conn), vec![None, Some(100.0), None]);
        redo(&mut conn, 7).unwrap().unwrap();
        assert_eq!(bpms(&conn), vec![Some(125.5), Some(100.0), None]);
    }

    #[test]
    fn override_reject_and_replace() {
        let mut conn = seed();
        save(&conn, TrackId(1), &sug("62", 0.9), 1).unwrap();
        // Corrige a oitava: aceita o dobro em vez do sugerido.
        let id = pending(&conn, Field::Bpm, 0.0, None).unwrap()[0].id;
        accept(&mut conn, &[id], Some("124"), 2).unwrap().unwrap();
        assert_eq!(bpms(&conn)[0], Some(124.0));

        save(&conn, TrackId(3), &sug("90", 0.7), 3).unwrap();
        save(&conn, TrackId(3), &sug("91", 0.8), 4).unwrap();
        let p = pending(&conn, Field::Bpm, 0.0, None).unwrap();
        assert_eq!(p.len(), 1, "a pendente antiga foi substituída");
        reject(&conn, &[p[0].id]).unwrap();
        assert_eq!(pending(&conn, Field::Bpm, 0.0, None).unwrap(), vec![]);
        assert_eq!(
            accept(&mut conn, &[p[0].id], None, 5).unwrap(),
            None,
            "já recusada"
        );
    }

    #[test]
    fn rejected_values_survive_clearing_pending() {
        let conn = seed();
        let genre = |v: &str| NewSuggestion {
            module: "genre",
            version: "g1",
            field: Field::Genre,
            value_json: serde_json::to_string(v).unwrap(),
            confidence: 0.8,
            alternatives_json: None,
        };
        save(&conn, TrackId(1), &genre("House"), 1).unwrap();
        save(&conn, TrackId(2), &genre("Techno"), 1).unwrap();
        let p = pending(&conn, Field::Genre, 0.0, None).unwrap();
        reject(&conn, &[p[0].id]).unwrap();
        assert_eq!(clear_pending(&conn, "genre").unwrap(), 1);
        assert_eq!(pending(&conn, Field::Genre, 0.0, None).unwrap(), vec![]);
        assert_eq!(
            rejected(&conn, "genre", Field::Genre).unwrap(),
            vec![(TrackId(1), "House".to_owned())]
        );
    }

    #[test]
    fn artifacts_are_upserted() {
        let conn = seed();
        save_artifact(&conn, TrackId(1), "bpm", "v1", "beatgrid", b"1").unwrap();
        save_artifact(&conn, TrackId(1), "bpm", "v2", "beatgrid", b"2").unwrap();
        let (v, blob): (String, Vec<u8>) = conn
            .query_row(
                "SELECT module_version, blob FROM analysis_artifact WHERE track_id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((v.as_str(), blob.as_slice()), ("v2", &b"2"[..]));
    }
}
