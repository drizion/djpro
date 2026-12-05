//! "Mostrar na pasta": abre o gerenciador de arquivos do sistema na faixa ou na pasta.
//! Só abre uma janela; nada é alterado no disco.

#![allow(clippy::needless_pass_by_value)]

use std::path::Path;

use djpro_core::ids::TrackId;
use djpro_db::query;
use tauri::State;

use crate::error::{IpcError, IpcResult};
use crate::state::AppState;

/// Abre a pasta do arquivo com ele selecionado (Windows e macOS) ou só a pasta (Linux).
fn reveal_file(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // O explorer devolve código de saída diferente de zero mesmo quando funciona.
        std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        open::that(path.parent().unwrap_or(path))
    }
}

/// Mostra o arquivo da faixa no gerenciador de arquivos.
#[tauri::command]
pub(crate) fn track_reveal(state: State<'_, AppState>, id: TrackId) -> IpcResult<()> {
    let file = state
        .with_db(|c| query::track_file(c, id))?
        .ok_or_else(|| IpcError::not_found("faixa sem arquivo"))?;
    if !file.path.exists() {
        return Err(IpcError::not_found("o arquivo não está neste computador"));
    }
    reveal_file(&file.path).map_err(|e| IpcError::internal(&e.to_string()))
}

/// Abre uma pasta da biblioteca no gerenciador de arquivos.
#[tauri::command]
pub(crate) fn folder_reveal(path: String) -> IpcResult<()> {
    let dir = Path::new(&path);
    if !dir.is_dir() {
        return Err(IpcError::not_found("a pasta não está neste computador"));
    }
    open::that(dir).map_err(|e| IpcError::internal(&e.to_string()))
}
