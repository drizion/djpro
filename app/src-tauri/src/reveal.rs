//! "Mostrar na pasta": abre o gerenciador de arquivos do sistema na faixa ou na pasta.
//! Só abre uma janela; nada é alterado no disco.

#![allow(clippy::needless_pass_by_value)]

use std::path::Path;

use djpro_core::ids::TrackId;
use djpro_core::workspace::clean_path;
use djpro_db::query;
use tauri::State;

use crate::error::{IpcError, IpcResult};
use crate::state::AppState;

/// Argumento `/select` do Explorer para um arquivo.
///
/// O banco guarda a pasta da biblioteca com `/` (`C:/Musicas`) e a faixa com `/` também
/// (`Sub/a.mp3`), então o caminho chega misturado (`C:/Musicas\Sub/a.mp3`). O Explorer só entende
/// `/select` com barras invertidas: com `/` ele ignora o pedido e abre a pasta padrão. `clean_path`
/// também tira `..` e `.` (pastas relativas ao `.djpro`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn explorer_select_arg(path: &Path) -> String {
    format!("/select,\"{}\"", clean_path(path).display())
}

/// Abre a pasta do arquivo com ele selecionado (Windows e macOS) ou só a pasta (Linux).
fn reveal_file(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // O explorer devolve código de saída diferente de zero mesmo quando funciona.
        std::process::Command::new("explorer")
            .raw_arg(explorer_select_arg(path))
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
    let dir = clean_path(Path::new(&path));
    if !dir.is_dir() {
        return Err(IpcError::not_found("a pasta não está neste computador"));
    }
    open::that(dir).map_err(|e| IpcError::internal(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn explorer_gets_backslashes_even_with_a_mixed_library_path() {
        // Como o banco entrega: raiz com `/` e `Sub/arquivo` com `/`, juntos por `\`.
        let path = Path::new("C:/Users/ana/Musicas").join("Sets/Funk/faixa.mp3");
        assert_eq!(
            explorer_select_arg(&path),
            r#"/select,"C:\Users\ana\Musicas\Sets\Funk\faixa.mp3""#
        );
    }

    #[cfg(windows)]
    #[test]
    fn explorer_path_resolves_relative_library_folders() {
        let path = Path::new(r"C:\Users\ana\Sets\..\Musicas").join("a.mp3");
        assert_eq!(
            explorer_select_arg(&path),
            r#"/select,"C:\Users\ana\Musicas\a.mp3""#
        );
    }

    #[test]
    fn explorer_arg_keeps_the_file_name() {
        let arg = explorer_select_arg(Path::new("/m/Sets/faixa (Mix).mp3"));
        assert!(arg.starts_with("/select,\"") && arg.ends_with("faixa (Mix).mp3\""));
    }
}
