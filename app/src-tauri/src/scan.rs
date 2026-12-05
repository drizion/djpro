//! Escaneamento em segundo plano e estatísticas da biblioteca.
//!
//! Eventos emitidos para a UI:
//! - `scan://progress` → [`JobProgress`]
//! - `scan://done`     → [`ScanDone`]
//! - `scan://failed`   → [`IpcError`]

// `#[tauri::command]` recebe argumentos e `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::Path;

use djpro_core::jobs::{CancelToken, JobProgress, ProgressSink};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    state::AppState,
};

#[derive(Debug, Clone, Serialize)]
pub(crate) struct StatsDto {
    total: i64,
    total_bytes: i64,
    by_format: Vec<(String, i64)>,
    missing_artist: i64,
    missing_title: i64,
    missing_genre: i64,
    genre_unconfirmed: i64,
    missing_bpm: i64,
    low_bitrate: i64,
    corrupt: i64,
    missing_files: i64,
    possible_duplicates: i64,
}

impl From<djpro_db::library::LibraryStats> for StatsDto {
    fn from(s: djpro_db::library::LibraryStats) -> Self {
        Self {
            total: s.total,
            total_bytes: s.total_bytes,
            by_format: s.by_format,
            missing_artist: s.missing_artist,
            missing_title: s.missing_title,
            missing_genre: s.missing_genre,
            genre_unconfirmed: s.genre_unconfirmed,
            missing_bpm: s.missing_bpm,
            low_bitrate: s.low_bitrate,
            corrupt: s.corrupt,
            missing_files: s.missing_files,
            possible_duplicates: s.possible_duplicates,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ScanDone {
    report: djpro_scan::ScanReport,
    stats: StatsDto,
}

struct EventSink(AppHandle);

impl ProgressSink for EventSink {
    fn report(&self, progress: JobProgress) {
        if let Err(e) = self.0.emit("scan://progress", progress) {
            tracing::debug!(error = %e, "falha ao emitir progresso");
        }
    }
}

/// Inicia o escaneamento da área aberta. Retorna na hora; o resultado chega por evento.
#[tauri::command]
pub(crate) fn scan_start(app: AppHandle, state: State<'_, AppState>) -> IpcResult<()> {
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    let cancel = {
        let mut running = state
            .scan
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };

    std::thread::Builder::new()
        .name("scan".into())
        .spawn(move || {
            let result = run(&ws, &app, &cancel);
            let st = app.state::<AppState>();
            *st.scan
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            let emitted = match result {
                Ok(done) => {
                    // Faixas novas ou alteradas: lê as capas embutidas em segundo plano.
                    crate::artwork::start_extraction(&app);
                    app.emit("scan://done", done)
                }
                Err(e) => app.emit("scan://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim do escaneamento");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

fn run(
    ws: &djpro_core::workspace::Workspace,
    app: &AppHandle,
    cancel: &CancelToken,
) -> IpcResult<ScanDone> {
    let mut conn = djpro_db::open(&ws.cache_dir())?;
    let report = djpro_scan::scan_workspace(ws, &mut conn, &EventSink(app.clone()), cancel)?;
    let stats = djpro_db::library::stats(&conn)?.into();
    Ok(ScanDone { report, stats })
}

#[tauri::command]
pub(crate) fn scan_cancel(state: State<'_, AppState>) {
    if let Some(t) = state
        .scan
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
    {
        t.cancel();
    }
}

#[tauri::command(async)]
pub(crate) fn library_stats(state: State<'_, AppState>) -> IpcResult<StatsDto> {
    let cache = lock(&state)
        .as_ref()
        .map(djpro_core::workspace::Workspace::cache_dir)
        .ok_or_else(IpcError::no_workspace)?;
    stats_at(&cache)
}

fn stats_at(cache: &Path) -> IpcResult<StatsDto> {
    let conn = djpro_db::open(cache)?;
    Ok(djpro_db::library::stats(&conn)?.into())
}
