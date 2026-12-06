//! Waveform de uma faixa (spec §10.7), com cache em disco na pasta da área de trabalho.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use djpro_audio::waveform::{self, Waveform};
use djpro_core::ids::TrackId;
use djpro_db::query;
use tauri::{State, ipc::Response};

use crate::{
    error::{IpcError, IpcResult},
    state::{AppState, guard},
};

/// Gera (ou lê do cache) a waveform. Devolve os bytes de [`Waveform::to_bytes`] como
/// `ArrayBuffer`, sem passar por JSON.
#[tauri::command]
pub(crate) async fn track_waveform(state: State<'_, AppState>, id: TrackId) -> IpcResult<Response> {
    let file = state
        .with_db(|c| query::track_file(c, id))?
        .ok_or_else(|| IpcError::not_found("faixa sem arquivo"))?;
    let cache_dir = guard(&state.workspace)
        .as_ref()
        .map(|w| w.cache_dir().join("waveforms"))
        .ok_or_else(IpcError::no_workspace)?;
    let cache = cache_dir.join(format!(
        "{}-{}-{}.djw",
        id.0,
        file.file_size.unwrap_or(0),
        file.mtime.unwrap_or(0)
    ));

    let bytes = tauri::async_runtime::spawn_blocking(move || load_or_generate(&file.path, &cache))
        .await
        .map_err(|e| IpcError::internal(&e.to_string()))??;
    Ok(Response::new(bytes))
}

fn load_or_generate(path: &Path, cache: &PathBuf) -> IpcResult<Vec<u8>> {
    if let Ok(bytes) = std::fs::read(cache)
        && Waveform::from_bytes(&bytes).is_ok()
    {
        return Ok(bytes);
    }
    let bytes = waveform::generate(path)?.to_bytes();
    // O cache é só otimização: falhar ao gravar não impede de mostrar a waveform.
    if let Some(dir) = cache.parent()
        && std::fs::create_dir_all(dir).is_ok()
        && let Err(e) = std::fs::write(cache, &bytes)
    {
        tracing::warn!(error = %e, "não foi possível gravar o cache da waveform");
    }
    Ok(bytes)
}

/// Caminho do arquivo da faixa para tocar a prévia. Libera só esse arquivo no protocolo
/// `asset:` (o escopo começa vazio), então a interface nunca lê o disco além do que toca.
#[tauri::command]
pub(crate) fn track_audio_path(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: TrackId,
) -> IpcResult<String> {
    use tauri::Manager;
    let file = state
        .with_db(|c| query::track_file(c, id))?
        .ok_or_else(|| IpcError::not_found("faixa sem arquivo"))?;
    // A pasta de músicas pode estar guardada como `..\musicas` (relativa ao `.djpro`); o protocolo
    // `asset:` recusa qualquer `..`, então o caminho vai limpo para a interface.
    let path = djpro_core::workspace::clean_path(&file.path);
    app.asset_protocol_scope()
        .allow_file(&path)
        .map_err(|e| IpcError::internal(&e.to_string()))?;
    Ok(path.to_string_lossy().into_owned())
}
