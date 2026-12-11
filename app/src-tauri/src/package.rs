//! Pacote portátil `.djpropack` (spec §7.10): levar a biblioteca analisada (e, se o DJ quiser, as
//! músicas) para outro computador.
//!
//! Eventos para a UI:
//! - `package://progress` → [`JobProgress`]
//! - `package://done`     → [`PackageDone`]
//! - `package://failed`   → [`IpcError`]

// `#[tauri::command]` recebe argumentos e `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use djpro_core::jobs::{CancelToken, JobProgress, ProgressSink};
use djpro_package::{ExportOptions, Header, Package, Variant};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    state::{AppState, guard},
};

impl From<djpro_package::Error> for IpcError {
    fn from(e: djpro_package::Error) -> Self {
        // Pacote inválido, já existente ou cancelado é erro de entrada, não do app.
        match e {
            djpro_package::Error::Io { .. } | djpro_package::Error::Zip(_) => {
                tracing::warn!(error = %e, "erro no pacote portátil");
            }
            _ => tracing::info!(error = %e, "pacote portátil recusado"),
        }
        Self {
            code: e.code(),
            detail: e.to_string(),
        }
    }
}

struct EventSink(AppHandle);

impl ProgressSink for EventSink {
    fn report(&self, progress: JobProgress) {
        if let Err(e) = self.0.emit("package://progress", progress) {
            tracing::debug!(error = %e, "falha ao emitir progresso");
        }
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// O que um pacote levaria agora, para a tela avisar antes de gravar.
#[derive(Debug, Serialize)]
pub(crate) struct PackageEstimate {
    /// Faixas da biblioteca com arquivo presente.
    tracks: usize,
    /// Bytes de música que a variante completa levaria.
    audio_bytes: i64,
    /// Faixas sem assinatura: a variante leve deixa essas de fora.
    without_signature: i64,
}

#[tauri::command(async)]
pub(crate) fn package_estimate(state: State<'_, AppState>) -> IpcResult<PackageEstimate> {
    state.with_db(|c| {
        let files = djpro_db::export::library_files(c)?;
        let (done, total) = djpro_db::signature::coverage(
            c,
            djpro_analysis::signature::SIGNATURE_VERSION,
            djpro_analysis::timbre::TIMBRE_VERSION,
        )?;
        Ok(PackageEstimate {
            tracks: files.len(),
            audio_bytes: files.iter().filter_map(|f| f.file_size).sum(),
            without_signature: total - done,
        })
    })
}

/// Lê só o resumo do pacote (não toca em nada): a tela mostra antes de importar.
#[tauri::command(async)]
pub(crate) fn package_inspect(path: PathBuf) -> IpcResult<Header> {
    Ok(Package::open(&path)?.header)
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum PackageDone {
    Exported {
        header: Header,
    },
    Imported {
        /// Músicas copiadas, já existentes e com nome trocado (só na variante completa).
        written: usize,
        reused: usize,
        renamed: usize,
        applied: djpro_package::Applied,
        /// Faixas desta biblioteca ainda sem assinatura (na variante leve, só essas podem
        /// ficar sem par até serem analisadas).
        signature_missing: i64,
    },
}

fn start(
    app: &AppHandle,
    state: &AppState,
    run: impl FnOnce(&AppHandle, &CancelToken) -> IpcResult<PackageDone> + Send + 'static,
) -> IpcResult<()> {
    let cancel = {
        let mut running = guard(&state.package);
        if running.is_some() {
            return Err(IpcError::new(
                "package-running",
                "já existe um pacote em andamento",
            ));
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    let app = app.clone();
    std::thread::Builder::new()
        .name("package".into())
        .spawn(move || {
            let result = run(&app, &cancel);
            *guard(&app.state::<AppState>().package) = None;
            let emitted = match result {
                Ok(done) => app.emit("package://done", done),
                Err(e) => app.emit("package://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim do pacote");
            }
        })
        .map_err(|e| IpcError::io(&e))?;
    Ok(())
}

/// Grava o pacote em `path` (que não pode existir). Retorna na hora; o resultado chega por evento.
#[tauri::command]
pub(crate) fn package_export_start(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    include_audio: bool,
) -> IpcResult<()> {
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    start(&app, &state, move |app, cancel| {
        let conn = djpro_db::open(&ws.cache_dir())?;
        let header = djpro_package::export(
            &conn,
            &ws.config,
            &path,
            &ExportOptions {
                variant: if include_audio {
                    Variant::Full
                } else {
                    Variant::Analyses
                },
                now: now(),
                app_version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            cancel,
            &EventSink(app.clone()),
        )?;
        Ok(PackageDone::Exported { header })
    })
}

/// Importa o pacote nesta área de trabalho: copia as músicas para `music_dir` (variante
/// completa) ou usa a pasta onde elas já estão (só análises), escaneia e aplica análises e
/// playlists. Pode ser repetido sem duplicar nada.
#[tauri::command]
pub(crate) fn package_import_start(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    music_dir: PathBuf,
    overwrite: bool,
) -> IpcResult<()> {
    if lock(&state).is_none() {
        return Err(IpcError::no_workspace());
    }
    start(&app, &state, move |app, cancel| {
        import(app, cancel, &path, &music_dir, overwrite)
    })
}

fn import(
    app: &AppHandle,
    cancel: &CancelToken,
    path: &Path,
    music_dir: &Path,
    overwrite: bool,
) -> IpcResult<PackageDone> {
    let state = app.state::<AppState>();
    let sink = EventSink(app.clone());
    let pkg = Package::open(path)?;
    let (mut written, mut reused, mut renamed) = (0, 0, 0);
    if pkg.header.variant == Variant::Full {
        let r = djpro_package::extract_audio(&pkg, music_dir, cancel, &sink)?;
        (written, reused, renamed) = (r.written, r.reused, r.renamed);
    }
    // A pasta entra na área de trabalho (se ainda não estiver) e é escaneada.
    let ws = {
        let mut g = lock(&state);
        let ws = g.as_mut().ok_or_else(IpcError::no_workspace)?;
        if !ws
            .config
            .sources
            .iter()
            .any(|s| ws.resolve_source(s) == music_dir)
        {
            ws.add_source(music_dir);
            ws.save()?;
        }
        ws.clone()
    };
    let root = music_dir.to_string_lossy().replace('\\', "/");
    state.with_db(|c| djpro_db::library::set_source_excluded(c, &root, false))?;
    {
        let mut conn = djpro_db::open(&ws.cache_dir())?;
        djpro_scan::scan_workspace(&ws, &mut conn, &sink, cancel)?;
    }
    crate::artwork::start_extraction(app);
    let placed = djpro_package::locate_placed(&pkg, music_dir);
    let (applied, signature_missing) = state.with_db(|c| {
        let applied = djpro_package::apply(
            c,
            &pkg,
            &placed,
            &djpro_analysis::signature::coverage,
            overwrite,
            now(),
        )
        .map_err(|e| match e {
            djpro_package::Error::Db(e) => e,
            other => {
                tracing::warn!(error = %other, "falha ao aplicar o pacote");
                djpro_db::Error::Invalid {
                    field: "package",
                    value: other.to_string(),
                }
            }
        })?;
        let (done, total) = djpro_db::signature::coverage(
            c,
            djpro_analysis::signature::SIGNATURE_VERSION,
            djpro_analysis::timbre::TIMBRE_VERSION,
        )?;
        Ok((applied, total - done))
    })?;
    Ok(PackageDone::Imported {
        written,
        reused,
        renamed,
        applied,
        signature_missing,
    })
}

#[tauri::command]
pub(crate) fn package_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.package).as_ref() {
        t.cancel();
    }
}
