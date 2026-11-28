//! Exportação (spec §9): prévia ao vivo e cópia dos arquivos para a estrutura montada pelo
//! usuário. Só **copia** (o original nunca é tocado) e nunca sobrescreve um arquivo diferente.
//! A execução vira uma ação do histórico: Ctrl+Z manda as cópias para a lixeira.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use djpro_core::{
    history::Origin,
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::export::{self, ExportRow};
use djpro_export::{ExportConfig, ExportTrack, Node, Plan, plan, tree};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    state::{AppState, guard},
};

fn to_track(r: &ExportRow) -> ExportTrack {
    let rel = Path::new(&r.rel_path);
    ExportTrack {
        id: r.id.0,
        src: r.path.clone(),
        file_size: r.file_size,
        rel_dir: rel
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default(),
        orig_stem: rel
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        ext: rel
            .extension()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        title: r.title.clone(),
        artist: r.artist.clone(),
        genre: r.genre.clone(),
        bpm: r.bpm,
        key: r.key.clone(),
        rating: r.rating,
        year: r.year,
        version: r.version.clone(),
    }
}

fn make_plan(state: &AppState, config: &ExportConfig, ids: Option<&[TrackId]>) -> IpcResult<Plan> {
    let rows = state.with_db(|c| export::tracks(c, ids))?;
    let tracks: Vec<ExportTrack> = rows.iter().map(to_track).collect();
    Ok(plan(&tracks, config))
}

#[derive(Debug, Serialize)]
pub(crate) struct Sample {
    from: String,
    to: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct PreviewDto {
    total: usize,
    bytes: i64,
    conflicts: usize,
    too_long: usize,
    tree: Node,
    /// Alguns "antes → depois" para a lista de exemplo.
    samples: Vec<Sample>,
}

/// Quantos exemplos "antes → depois" a prévia traz.
const SAMPLE_PAIRS: usize = 12;

/// Prévia da exportação: a árvore de pastas real com as faixas da biblioteca (ou só `ids`).
/// Não toca em nenhum arquivo.
#[tauri::command]
pub(crate) fn export_preview(
    state: State<'_, AppState>,
    config: ExportConfig,
    root_name: String,
    ids: Option<Vec<TrackId>>,
) -> IpcResult<PreviewDto> {
    let p = make_plan(&state, &config, ids.as_deref())?;
    let samples = p
        .items
        .iter()
        .take(SAMPLE_PAIRS)
        .map(|i| Sample {
            from: i
                .src
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            to: i.dest_rel.clone(),
        })
        .collect();
    Ok(PreviewDto {
        total: p.items.len(),
        bytes: p.items.iter().map(|i| i.size).sum(),
        conflicts: p.conflicts,
        too_long: p.too_long,
        tree: tree(&p, &root_name),
        samples,
    })
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Failure {
    id: i64,
    /// `exists` (já havia um arquivo diferente com o nome) ou um código de erro (`io`...).
    code: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ExportDone {
    copied: usize,
    /// Já estavam no destino com o mesmo tamanho (exportação incremental).
    unchanged: usize,
    failed: Vec<Failure>,
    canceled: bool,
    bytes: i64,
    can_undo: bool,
}

/// Inicia a exportação. Retorna na hora; andamento em `export://progress`, fim em
/// `export://done` (ou `export://failed`).
#[tauri::command]
pub(crate) fn export_start(
    app: AppHandle,
    state: State<'_, AppState>,
    config: ExportConfig,
    destination: String,
    ids: Option<Vec<TrackId>>,
) -> IpcResult<()> {
    lock(&state).as_ref().ok_or_else(IpcError::no_workspace)?;
    if destination.trim().is_empty() {
        return Err(IpcError {
            code: "invalid-value",
            detail: "destino vazio".into(),
        });
    }
    let cancel = {
        let mut running = guard(&state.export);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    std::thread::Builder::new()
        .name("export".into())
        .spawn(move || {
            let result = run(
                &app,
                &config,
                &PathBuf::from(&destination),
                ids.as_deref(),
                &cancel,
            );
            *guard(&app.state::<AppState>().export) = None;
            let emitted = match result {
                Ok(done) => app.emit("export://done", done),
                Err(e) => app.emit("export://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da exportação");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn export_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.export).as_ref() {
        t.cancel();
    }
}

enum Outcome {
    Copied,
    Unchanged,
}

/// Copia um arquivo para `dst` via temporário. Nunca sobrescreve: se já existe com o mesmo
/// tamanho conta como já exportado; com tamanho diferente, é recusado.
fn copy_one(src: &Path, dst: &Path, size: i64) -> Result<Outcome, &'static str> {
    if let Ok(meta) = std::fs::metadata(dst) {
        return if i64::try_from(meta.len()).ok() == Some(size) {
            Ok(Outcome::Unchanged)
        } else {
            Err("exists")
        };
    }
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|_| "io")?;
    }
    let tmp = dst.with_file_name(format!(
        ".{}.djpro-tmp",
        dst.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    let copied = std::fs::copy(src, &tmp).map_err(|e| {
        tracing::warn!(erro = %e, "falha ao copiar");
        "io"
    });
    let result = copied.and_then(|n| {
        if i64::try_from(n).ok() == Some(size) || size == 0 {
            std::fs::rename(&tmp, dst).map_err(|_| "io")
        } else {
            Err("io")
        }
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map(|()| Outcome::Copied)
}

fn run(
    app: &AppHandle,
    config: &ExportConfig,
    dest: &Path,
    ids: Option<&[TrackId]>,
    cancel: &CancelToken,
) -> IpcResult<ExportDone> {
    let state = app.state::<AppState>();
    let p = make_plan(&state, config, ids)?;
    let total = p.items.len() as u64;

    let (mut copied, mut unchanged, mut bytes) = (Vec::new(), 0usize, 0i64);
    let mut failed = Vec::new();
    for (n, item) in p.items.iter().enumerate() {
        if cancel.is_canceled() {
            break;
        }
        let target = item
            .dest_rel
            .split('/')
            .fold(dest.to_path_buf(), |a, c| a.join(c));
        match copy_one(&item.src, &target, item.size) {
            Ok(Outcome::Copied) => {
                bytes += item.size;
                copied.push((Some(TrackId(item.id)), target));
            }
            Ok(Outcome::Unchanged) => unchanged += 1,
            Err(code) => failed.push(Failure { id: item.id, code }),
        }
        let _ = app.emit(
            "export://progress",
            JobProgress {
                done: n as u64 + 1,
                total: Some(total),
                stage_key: "job-export".into(),
            },
        );
    }

    let now = jiff::Timestamp::now().as_second();
    let dest_text = dest.to_string_lossy().into_owned();
    let can_undo = state.with_db(|c| {
        export::record_exported(c, &copied, "history-export", &dest_text, &Origin::User, now)?;
        Ok(djpro_db::edit::can_undo_redo(c)?.0)
    })?;
    Ok(ExportDone {
        copied: copied.len(),
        unchanged,
        failed,
        canceled: cancel.is_canceled(),
        bytes,
        can_undo,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn copies_incrementally_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.wav");
        std::fs::write(&src, b"audio!").unwrap();
        let dst = dir.path().join("out/House/a.wav");

        assert!(matches!(copy_one(&src, &dst, 6), Ok(Outcome::Copied)));
        assert_eq!(std::fs::read(&dst).unwrap(), b"audio!");
        // Segunda vez: já está lá com o mesmo tamanho.
        assert!(matches!(copy_one(&src, &dst, 6), Ok(Outcome::Unchanged)));
        // Arquivo diferente no destino: recusa e não mexe nele.
        std::fs::write(&dst, b"outro arquivo").unwrap();
        assert_eq!(copy_one(&src, &dst, 6).err(), Some("exists"));
        assert_eq!(std::fs::read(&dst).unwrap(), b"outro arquivo");
        // Origem inexistente: erro, sem temporário sobrando.
        let missing = dir.path().join("nada.wav");
        let dst2 = dir.path().join("out/b.wav");
        assert_eq!(copy_one(&missing, &dst2, 1).err(), Some("io"));
        assert!(!dir.path().join("out/.b.wav.djpro-tmp").exists());
    }
}
