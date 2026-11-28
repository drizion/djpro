//! Estado global do app (gerenciado pelo Tauri).

use std::sync::Mutex;

use djpro_core::{jobs::CancelToken, workspace::Workspace};

#[derive(Debug, Default)]
pub(crate) struct AppState {
    /// Área de trabalho aberta (por enquanto uma por processo).
    pub workspace: Mutex<Option<Workspace>>,
    /// Escaneamento em andamento, se houver.
    pub scan: Mutex<Option<CancelToken>>,
}
