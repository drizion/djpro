//! Listas inteligentes (spec §10.1): filtros da Biblioteca salvos com um nome, e playlists manuais
//! (com pastas de playlists). Toda mudança entra no histórico (Ctrl+Z).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_db::{
    manual_playlists::{self, ManualPlaylist},
    playlists::{self, SmartList},
};
use serde::Serialize;
use tauri::State;

use crate::{
    error::IpcResult,
    library::{ChangeResult, change_result},
    state::AppState,
};

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

#[tauri::command]
pub(crate) fn smart_lists(state: State<'_, AppState>) -> IpcResult<Vec<SmartList>> {
    state.with_db(|c| playlists::list(c))
}

#[derive(Debug, Serialize)]
pub(crate) struct Created {
    pub(crate) id: i64,
    #[serde(flatten)]
    pub(crate) change: ChangeResult,
}

/// Salva o filtro `query` (JSON da consulta da Biblioteca) como lista inteligente.
#[tauri::command]
pub(crate) fn smart_create(
    state: State<'_, AppState>,
    name: String,
    query: String,
) -> IpcResult<Created> {
    state.with_db(|c| {
        let (id, a) = playlists::create(c, &name, &query, now())?;
        Ok(Created {
            id,
            change: change_result(c, Some(a))?,
        })
    })
}

/// Renomeia e/ou troca o filtro.
#[tauri::command]
pub(crate) fn smart_update(
    state: State<'_, AppState>,
    id: i64,
    name: Option<String>,
    query: Option<String>,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = playlists::update(c, id, name.as_deref(), query.as_deref(), now())?;
        change_result(c, a)
    })
}

#[tauri::command]
pub(crate) fn smart_delete(state: State<'_, AppState>, id: i64) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = playlists::delete(c, id, now())?;
        change_result(c, a)
    })
}

/// Playlists manuais e pastas de playlists (a UI monta a árvore pelo `parent_id`).
#[tauri::command]
pub(crate) fn playlist_list(state: State<'_, AppState>) -> IpcResult<Vec<ManualPlaylist>> {
    state.with_db(|c| manual_playlists::list(c))
}

/// Ids das faixas de uma playlist manual, na ordem dela.
#[tauri::command]
pub(crate) fn playlist_tracks(state: State<'_, AppState>, id: i64) -> IpcResult<Vec<i64>> {
    state.with_db(|c| manual_playlists::track_ids(c, id))
}

/// Cria uma playlist (ou, com `is_folder`, uma pasta de playlists), na raiz ou dentro de uma pasta.
#[tauri::command]
pub(crate) fn playlist_create(
    state: State<'_, AppState>,
    name: String,
    parent_id: Option<i64>,
    is_folder: bool,
) -> IpcResult<Created> {
    state.with_db(|c| {
        let (id, a) = manual_playlists::create(c, &name, parent_id, is_folder, now())?;
        Ok(Created {
            id,
            change: change_result(c, Some(a))?,
        })
    })
}

#[tauri::command]
pub(crate) fn playlist_rename(
    state: State<'_, AppState>,
    id: i64,
    name: String,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = manual_playlists::rename(c, id, &name, now())?;
        change_result(c, a)
    })
}

/// Move para outra pasta de playlists (`parent_id` vazio = raiz).
#[tauri::command]
pub(crate) fn playlist_move(
    state: State<'_, AppState>,
    id: i64,
    parent_id: Option<i64>,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = manual_playlists::move_to(c, id, parent_id, now())?;
        change_result(c, a)
    })
}

/// Apaga a playlist ou a pasta com o que há dentro; as faixas da biblioteca não são tocadas.
#[tauri::command]
pub(crate) fn playlist_delete(state: State<'_, AppState>, id: i64) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = manual_playlists::delete(c, id, now())?;
        change_result(c, a)
    })
}

#[tauri::command]
pub(crate) fn playlist_add_tracks(
    state: State<'_, AppState>,
    id: i64,
    track_ids: Vec<i64>,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = manual_playlists::add_tracks(c, id, &track_ids, now())?;
        change_result(c, a)
    })
}

#[tauri::command]
pub(crate) fn playlist_remove_tracks(
    state: State<'_, AppState>,
    id: i64,
    track_ids: Vec<i64>,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = manual_playlists::remove_tracks(c, id, &track_ids, now())?;
        change_result(c, a)
    })
}

/// Move um bloco de faixas para a posição `to` (0 = início) dentro da playlist.
#[tauri::command]
pub(crate) fn playlist_move_tracks(
    state: State<'_, AppState>,
    id: i64,
    track_ids: Vec<i64>,
    to: usize,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = manual_playlists::move_tracks(c, id, &track_ids, to, now())?;
        change_result(c, a)
    })
}
