//! Gerenciador de gêneros (spec §11): cada comando é uma ação do histórico, desfazível.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_core::{history::Origin, ids::GenreId};
use djpro_db::{
    edit::{self, ActionSummary},
    genres,
};
use serde::Serialize;
use tauri::State;

use crate::{error::IpcResult, state::AppState};

/// Resultado de uma operação de gênero. Sem linhas de faixas: a UI recarrega a tabela, já que
/// renomear ou mesclar pode mexer em milhares de faixas.
#[derive(Debug, Serialize)]
pub(crate) struct GenreResult {
    action: Option<ActionSummary>,
    can_undo: bool,
    can_redo: bool,
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn result(
    c: &rusqlite::Connection,
    action: Option<ActionSummary>,
) -> Result<GenreResult, djpro_db::Error> {
    let (can_undo, can_redo) = edit::can_undo_redo(c)?;
    Ok(GenreResult {
        action,
        can_undo,
        can_redo,
    })
}

#[tauri::command]
pub(crate) fn genre_create(
    state: State<'_, AppState>,
    name: String,
    color: Option<String>,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let (_, a) = genres::create(c, &name, color.as_deref(), &Origin::User, now())?;
        result(c, Some(a))
    })
}

#[tauri::command]
pub(crate) fn genre_rename(
    state: State<'_, AppState>,
    id: GenreId,
    name: String,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::rename(c, id, &name, &Origin::User, now())?;
        result(c, a)
    })
}

#[tauri::command]
pub(crate) fn genre_set_color(
    state: State<'_, AppState>,
    id: GenreId,
    color: String,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::set_color(c, id, &color, &Origin::User, now())?;
        result(c, a)
    })
}

#[tauri::command]
pub(crate) fn genre_set_favorite(
    state: State<'_, AppState>,
    id: GenreId,
    favorite: bool,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::set_favorite(c, id, favorite, &Origin::User, now())?;
        result(c, a)
    })
}

#[tauri::command]
pub(crate) fn genre_merge(
    state: State<'_, AppState>,
    from: GenreId,
    into: GenreId,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::merge(c, from, into, &Origin::User, now())?;
        result(c, Some(a))
    })
}

#[tauri::command]
pub(crate) fn genre_delete(
    state: State<'_, AppState>,
    id: GenreId,
    destination: Option<GenreId>,
) -> IpcResult<GenreResult> {
    state.with_db(|c| {
        let a = genres::delete(c, id, destination, &Origin::User, now())?;
        result(c, Some(a))
    })
}
