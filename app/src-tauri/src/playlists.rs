//! Listas inteligentes (spec §10.1): filtros da Biblioteca salvos com um nome. Criar, renomear,
//! trocar o filtro e apagar entram no histórico (Ctrl+Z).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_db::playlists::{self, SmartList};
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
