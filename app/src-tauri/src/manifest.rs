//! Manifesto portátil (spec §7.8): exportar as análises da biblioteca para um arquivo e importá-las
//! em outra, casando as faixas pela assinatura (não pelo nome nem pela pasta).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::PathBuf;

use djpro_db::manifest::{self, ExportReport, Level, Manifest, Options, Preview};
use serde::Serialize;
use tauri::State;

use crate::{
    error::{IpcError, IpcResult},
    state::AppState,
};

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn io(e: &std::io::Error) -> IpcError {
    IpcError {
        code: "io",
        detail: e.to_string(),
    }
}

fn read(path: &std::path::Path) -> IpcResult<Manifest> {
    let text = std::fs::read_to_string(path).map_err(|e| io(&e))?;
    Ok(manifest::parse(&text)?)
}

/// Grava o manifesto da biblioteca no arquivo escolhido.
#[tauri::command(async)]
pub(crate) fn manifest_export(
    state: State<'_, AppState>,
    path: PathBuf,
) -> IpcResult<ExportReport> {
    let (m, report) = state.with_db(|c| manifest::export(c, now()))?;
    let json = manifest::to_json(&m)?;
    std::fs::write(&path, json).map_err(|e| io(&e))?;
    Ok(report)
}

#[derive(Debug, Serialize)]
pub(crate) struct ManifestPreview {
    /// Faixas no arquivo.
    entries: usize,
    by_audio: usize,
    by_file: usize,
    by_fingerprint: usize,
    /// Faixas do arquivo sem par nesta biblioteca.
    unmatched: usize,
    /// O que mudaria.
    changes: Preview,
    /// Faixas desta biblioteca ainda sem assinatura calculada (podem casar depois de calculada).
    signature_missing: i64,
}

/// Mostra o que a importação faria, sem gravar nada.
#[tauri::command(async)]
pub(crate) fn manifest_preview(
    state: State<'_, AppState>,
    path: PathBuf,
    overwrite: bool,
) -> IpcResult<ManifestPreview> {
    let m = read(&path)?;
    state.with_db(|c| {
        let matches = manifest::match_entries(c, &m, &djpro_analysis::signature::coverage)?;
        let work = manifest::collect(c, &m, &matches, Options { overwrite })?;
        let count = |l: Level| matches.iter().filter(|x| x.level == l).count();
        let mut paired: Vec<usize> = matches.iter().map(|x| x.entry).collect();
        paired.sort_unstable();
        paired.dedup();
        let (done, total) = djpro_db::signature::coverage(
            c,
            djpro_analysis::signature::SIGNATURE_VERSION,
            djpro_analysis::timbre::TIMBRE_VERSION,
        )?;
        Ok(ManifestPreview {
            entries: m.tracks.len(),
            by_audio: count(Level::AudioHash),
            by_file: count(Level::FileHash),
            by_fingerprint: count(Level::Fingerprint),
            unmatched: m.tracks.len() - paired.len(),
            changes: work.preview(),
            signature_missing: total - done,
        })
    })
}

#[derive(Debug, Serialize)]
pub(crate) struct ManifestImported {
    changes: Preview,
    can_undo: bool,
    can_redo: bool,
}

/// Aplica o manifesto. Metadados e cues entram no histórico (desfazíveis).
#[tauri::command(async)]
pub(crate) fn manifest_import(
    state: State<'_, AppState>,
    path: PathBuf,
    overwrite: bool,
) -> IpcResult<ManifestImported> {
    let m = read(&path)?;
    state.with_db(|c| {
        let matches = manifest::match_entries(c, &m, &djpro_analysis::signature::coverage)?;
        let work = manifest::collect(c, &m, &matches, Options { overwrite })?;
        let applied = manifest::apply(c, &work, now())?;
        let (can_undo, can_redo) = djpro_db::edit::can_undo_redo(c)?;
        Ok(ManifestImported {
            changes: applied.preview,
            can_undo,
            can_redo,
        })
    })
}
