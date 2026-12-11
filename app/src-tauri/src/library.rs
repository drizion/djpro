//! Biblioteca: consulta da tabela, gêneros, edição de metadados e histórico (spec §4.4, §10).

// `#[tauri::command]` recebe argumentos e `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_core::{history::Origin, ids::TrackId};
use djpro_db::{
    edit::{self, ActionSummary, Edit, Field},
    history::{self, EntityHistoryEntry},
    query::{
        self, ArtistCount, BpmCount, GenreCount, SourceFolders, TrackPage, TrackQuery, TrackRow,
    },
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::{error::IpcResult, state::AppState};

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

#[tauri::command]
pub(crate) fn library_query(state: State<'_, AppState>, query: TrackQuery) -> IpcResult<TrackPage> {
    state.with_db(|c| query::list_tracks(c, &query))
}

#[tauri::command]
pub(crate) fn genres_list(state: State<'_, AppState>) -> IpcResult<Vec<GenreCount>> {
    state.with_db(|c| query::genres_with_counts(c))
}

/// BPMs mais comuns da biblioteca, para sugerir como favoritos nos Ajustes.
#[tauri::command]
pub(crate) fn bpm_common(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> IpcResult<Vec<BpmCount>> {
    state.with_db(|c| query::common_bpms(c, limit.unwrap_or(8)))
}

/// Artistas da biblioteca para o filtro do Garimpo; `search` filtra por trecho do nome.
#[tauri::command]
pub(crate) fn artists_list(
    state: State<'_, AppState>,
    search: Option<String>,
    limit: Option<u32>,
) -> IpcResult<Vec<ArtistCount>> {
    state.with_db(|c| query::artists(c, search.as_deref().unwrap_or(""), limit.unwrap_or(60)))
}

/// Pastas adicionadas e suas subpastas, com o total de faixas de cada uma.
#[tauri::command]
pub(crate) fn folders_list(state: State<'_, AppState>) -> IpcResult<Vec<SourceFolders>> {
    state.with_db(|c| query::folder_tree(c))
}

#[derive(Debug, Deserialize)]
pub(crate) struct EditDto {
    field: Field,
    value: Option<String>,
}

/// Resultado de qualquer mudança: a ação registrada (se houve) e as linhas atualizadas.
#[derive(Debug, Serialize)]
pub(crate) struct ChangeResult {
    pub(crate) action: Option<ActionSummary>,
    pub(crate) rows: Vec<TrackRow>,
    can_undo: bool,
    can_redo: bool,
}

pub(crate) fn change_result(
    c: &rusqlite::Connection,
    action: Option<ActionSummary>,
) -> Result<ChangeResult, djpro_db::Error> {
    let rows = match &action {
        Some(a) => query::tracks_by_ids(c, &a.tracks)?,
        None => Vec::new(),
    };
    let (can_undo, can_redo) = edit::can_undo_redo(c)?;
    Ok(ChangeResult {
        action,
        rows,
        can_undo,
        can_redo,
    })
}

#[tauri::command]
pub(crate) fn tracks_update(
    state: State<'_, AppState>,
    ids: Vec<TrackId>,
    edits: Vec<EditDto>,
    origin: Option<String>,
    screen: Option<String>,
) -> IpcResult<ChangeResult> {
    let edits: Vec<Edit> = edits
        .into_iter()
        .map(|e| Edit {
            field: e.field,
            value: e.value,
        })
        .collect();
    let origin = match origin.as_deref() {
        Some("garimpo") => Origin::Garimpo,
        _ => Origin::User,
    };
    state.with_db(|c| {
        let a = edit::apply(c, &ids, &edits, &origin, screen.as_deref(), now())?;
        change_result(c, a)
    })
}

#[tauri::command]
pub(crate) fn history_undo(state: State<'_, AppState>) -> IpcResult<ChangeResult> {
    if let Some(res) = crate::duplicates::file_history_step(&state, false)? {
        return Ok(res);
    }
    let res = state.with_db(|c| {
        let a = edit::undo(c, now())?;
        change_result(c, a)
    })?;
    crate::consolidate::after_history(&state, res.action.as_ref())?;
    Ok(res)
}

#[tauri::command]
pub(crate) fn history_redo(state: State<'_, AppState>) -> IpcResult<ChangeResult> {
    if let Some(res) = crate::duplicates::file_history_step(&state, true)? {
        return Ok(res);
    }
    let res = state.with_db(|c| {
        let a = edit::redo(c, now())?;
        change_result(c, a)
    })?;
    crate::consolidate::after_history(&state, res.action.as_ref())?;
    Ok(res)
}

#[derive(Debug, Serialize)]
pub(crate) struct HistoryState {
    can_undo: bool,
    can_redo: bool,
}

#[tauri::command]
pub(crate) fn history_state(state: State<'_, AppState>) -> IpcResult<HistoryState> {
    state.with_db(|c| {
        let (can_undo, can_redo) = edit::can_undo_redo(c)?;
        Ok(HistoryState { can_undo, can_redo })
    })
}

/// Histórico de um arquivo (spec §4.4.3), do mais recente ao mais antigo.
#[tauri::command]
pub(crate) fn track_history(
    state: State<'_, AppState>,
    id: TrackId,
) -> IpcResult<Vec<EntityHistoryEntry>> {
    state.with_db(|c| history::for_entity(c, djpro_core::history::Entity::Track, id.0))
}
