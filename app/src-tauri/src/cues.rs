//! Cue points, hot cues e loops da waveform (spec §10.7.2). As posições vêm e vão em ms **do arquivo**;
//! o banco guarda na linha do tempo da gravação (§10.7.3).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_core::{history::Origin, ids::TrackId};
use djpro_db::{
    cues::{self, Cue, Patch},
    edit::{self, ActionSummary},
    suggestions,
};
use serde::Serialize;
use tauri::State;

use crate::{error::IpcResult, state::AppState};

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Cues atuais da faixa mais o estado dos botões de desfazer/refazer.
#[derive(Debug, Serialize)]
pub(crate) struct CueResult {
    cues: Vec<Cue>,
    action: Option<ActionSummary>,
    can_undo: bool,
    can_redo: bool,
}

fn result(
    c: &rusqlite::Connection,
    track: TrackId,
    action: Option<ActionSummary>,
) -> Result<CueResult, djpro_db::Error> {
    let (can_undo, can_redo) = edit::can_undo_redo(c)?;
    Ok(CueResult {
        cues: cues::list(c, track)?,
        action,
        can_undo,
        can_redo,
    })
}

/// Beatgrid da faixa (ms do arquivo): tempo 1 do primeiro compasso e início de frase.
#[derive(Debug, Serialize)]
pub(crate) struct Beatgrid {
    first_beat_ms: f64,
    phrase_start_ms: Option<f64>,
}

/// Beatgrid detectado pelo módulo de BPM ou marcado pelo usuário, se houver.
#[tauri::command]
pub(crate) fn track_beatgrid(
    state: State<'_, AppState>,
    track: TrackId,
) -> IpcResult<Option<Beatgrid>> {
    state.with_db(|c| {
        let json = suggestions::artifact(c, track, "bpm", "beatgrid")?
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
        Ok(json.and_then(|v| {
            Some(Beatgrid {
                first_beat_ms: v.get("first_beat_ms")?.as_f64()?,
                phrase_start_ms: v.get("phrase_start_ms").and_then(serde_json::Value::as_f64),
            })
        }))
    })
}

/// Resultado de marcar o tempo 1: a ação registrada (se algo mudou) e os botões de desfazer/refazer.
#[derive(Debug, Serialize)]
pub(crate) struct BeatgridResult {
    action: Option<ActionSummary>,
    can_undo: bool,
    can_redo: bool,
}

/// O usuário corrige o tempo 1 (e, com ele, o início das frases). Entra no histórico como ação
/// desfazível, na mesma transação da gravação do beatgrid.
#[tauri::command]
pub(crate) fn track_beatgrid_set(
    state: State<'_, AppState>,
    track: TrackId,
    first_beat_ms: f64,
) -> IpcResult<BeatgridResult> {
    state.with_db(|c| {
        let action = djpro_db::cues::set_beatgrid(c, track, first_beat_ms, &Origin::User, now())?;
        let (can_undo, can_redo) = edit::can_undo_redo(c)?;
        Ok(BeatgridResult {
            action,
            can_undo,
            can_redo,
        })
    })
}

#[tauri::command]
pub(crate) fn cue_list(state: State<'_, AppState>, track: TrackId) -> IpcResult<Vec<Cue>> {
    state.with_db(|c| cues::list(c, track))
}

#[tauri::command]
pub(crate) fn cue_set_hot(
    state: State<'_, AppState>,
    track: TrackId,
    slot: char,
    position_ms: i64,
    length_ms: Option<i64>,
) -> IpcResult<CueResult> {
    state.with_db(|c| {
        let a = cues::set_hot(c, track, slot, position_ms, length_ms, &Origin::User, now())?;
        result(c, track, a)
    })
}

/// Loop de memória (spec §10.7.2).
#[tauri::command]
pub(crate) fn cue_add_loop(
    state: State<'_, AppState>,
    track: TrackId,
    position_ms: i64,
    length_ms: i64,
) -> IpcResult<CueResult> {
    state.with_db(|c| {
        let a = cues::add_loop(c, track, position_ms, length_ms, &Origin::User, now())?;
        result(c, track, Some(a))
    })
}

#[tauri::command]
pub(crate) fn cue_add_memory(
    state: State<'_, AppState>,
    track: TrackId,
    position_ms: i64,
) -> IpcResult<CueResult> {
    state.with_db(|c| {
        let a = cues::add_memory(c, track, position_ms, &Origin::User, now())?;
        result(c, track, Some(a))
    })
}

#[tauri::command]
pub(crate) fn cue_update(
    state: State<'_, AppState>,
    track: TrackId,
    cue: i64,
    patch: Patch,
) -> IpcResult<CueResult> {
    state.with_db(|c| {
        let a = cues::update(c, cue, &patch, &Origin::User, now())?;
        result(c, track, a)
    })
}

#[tauri::command]
pub(crate) fn cue_delete(
    state: State<'_, AppState>,
    track: TrackId,
    cue: i64,
) -> IpcResult<CueResult> {
    state.with_db(|c| {
        let a = cues::delete(c, cue, &Origin::User, now())?;
        result(c, track, Some(a))
    })
}
