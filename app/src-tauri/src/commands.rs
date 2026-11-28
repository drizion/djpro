//! Comandos IPC (`invoke` na UI). Nomes em `snake_case`: `<área>_<ação>`.
//! Os tipos de retorno têm espelho TypeScript em `app/ui/src/lib/ipc/`.

// `#[tauri::command]` recebe argumentos e `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::PathBuf;

use djpro_core::workspace::{Workspace, WorkspaceConfig};
use serde::Serialize;
use tauri::State;

use crate::{
    error::{IpcError, IpcResult},
    state::AppState,
};

#[derive(Debug, Serialize)]
pub(crate) struct AppInfo {
    version: &'static str,
    locale: &'static str,
}

#[tauri::command]
pub(crate) fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        locale: "pt-BR",
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct WorkspaceDto {
    file: PathBuf,
    config: WorkspaceConfig,
}

impl From<&Workspace> for WorkspaceDto {
    fn from(ws: &Workspace) -> Self {
        Self {
            file: ws.file().to_path_buf(),
            config: ws.config.clone(),
        }
    }
}

#[tauri::command]
pub(crate) fn workspace_create(
    state: State<'_, AppState>,
    file: PathBuf,
    name: String,
) -> IpcResult<WorkspaceDto> {
    let ws = Workspace::create(&file, name)?;
    djpro_db::open(&ws.cache_dir())?;
    let dto = WorkspaceDto::from(&ws);
    *lock(&state) = Some(ws);
    Ok(dto)
}

#[tauri::command]
pub(crate) fn workspace_open(state: State<'_, AppState>, file: PathBuf) -> IpcResult<WorkspaceDto> {
    let ws = Workspace::open(&file)?;
    djpro_db::open(&ws.cache_dir())?;
    let dto = WorkspaceDto::from(&ws);
    *lock(&state) = Some(ws);
    Ok(dto)
}

#[tauri::command]
pub(crate) fn workspace_current(state: State<'_, AppState>) -> Option<WorkspaceDto> {
    lock(&state).as_ref().map(WorkspaceDto::from)
}

#[tauri::command]
pub(crate) fn workspace_add_source(
    state: State<'_, AppState>,
    path: PathBuf,
) -> IpcResult<WorkspaceDto> {
    with_workspace(&state, |ws| {
        if !ws
            .config
            .sources
            .iter()
            .any(|s| ws.resolve_source(s) == path)
        {
            ws.add_source(&path);
            ws.save()?;
        }
        Ok(())
    })
}

#[tauri::command]
pub(crate) fn workspace_remove_source(
    state: State<'_, AppState>,
    index: usize,
) -> IpcResult<WorkspaceDto> {
    with_workspace(&state, |ws| {
        if index < ws.config.sources.len() {
            ws.config.sources.remove(index);
            ws.save()?;
        }
        Ok(())
    })
}

/// Conta arquivos de áudio de uma pasta (prévia antes de escanear). Roda fora da thread da UI.
#[tauri::command(async)]
pub(crate) fn folder_preview(path: PathBuf, recursive: bool) -> djpro_scan::FolderPreview {
    djpro_scan::preview_folder(&path, recursive)
}

/// Aplica uma mudança na área aberta e devolve o estado novo.
fn with_workspace(
    state: &AppState,
    f: impl FnOnce(&mut Workspace) -> Result<(), djpro_core::Error>,
) -> IpcResult<WorkspaceDto> {
    let mut guard = lock(state);
    let ws = guard.as_mut().ok_or_else(IpcError::no_workspace)?;
    f(ws)?;
    Ok(WorkspaceDto::from(&*ws))
}

#[derive(Debug, Serialize)]
pub(crate) struct IntegrationDto {
    id: &'static str,
    name: &'static str,
    available: bool,
}

#[tauri::command]
pub(crate) fn integrations_list() -> Vec<IntegrationDto> {
    djpro_integrations::all()
        .iter()
        .map(|s| {
            let i = s.info();
            IntegrationDto {
                id: i.id,
                name: i.name,
                available: i.status == djpro_integrations::Status::Available,
            }
        })
        .collect()
}

/// Mutex envenenado não deve derrubar o app: recupera o valor interno.
pub(crate) fn lock(state: &AppState) -> std::sync::MutexGuard<'_, Option<Workspace>> {
    state
        .workspace
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
