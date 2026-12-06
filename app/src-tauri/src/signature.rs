//! Módulo de assinatura (spec §7.4): calcula `audio_hash` e fingerprint das faixas em segundo
//! plano, em paralelo, e avisa o andamento por eventos (`signature://progress|done`). No mesmo
//! passe de decodificação sai o vetor de timbre da similaridade básica (§7.6).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::sync::mpsc;

use djpro_analysis::{signature::SIGNATURE_VERSION, timbre::TIMBRE_VERSION};
use djpro_core::jobs::{CancelToken, JobProgress};
use djpro_db::signature::{self, Computed};
use rayon::prelude::*;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    state::{AppState, guard},
};

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SignatureDone {
    computed: u64,
    /// Faixas sem assinatura possível (curtas demais ou ilegíveis).
    failed: u64,
    canceled: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct SignatureStatus {
    /// Faixas com assinatura válida.
    done: i64,
    total: i64,
    running: bool,
}

#[tauri::command]
pub(crate) fn signature_status(state: State<'_, AppState>) -> IpcResult<SignatureStatus> {
    let (done, total) =
        state.with_db(|c| signature::coverage(c, SIGNATURE_VERSION, TIMBRE_VERSION))?;
    Ok(SignatureStatus {
        done,
        total,
        running: guard(&state.signature).is_some(),
    })
}

/// Inicia o cálculo das assinaturas pendentes. Retorna na hora; o resultado chega por evento.
/// `sources` limita a análise a algumas pastas da biblioteca (ids de `folders_list`); sem ele,
/// analisa todas.
#[tauri::command]
pub(crate) fn signature_start(
    app: AppHandle,
    state: State<'_, AppState>,
    sources: Option<Vec<i64>>,
) -> IpcResult<()> {
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    let cancel = {
        let mut running = guard(&state.signature);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };

    std::thread::Builder::new()
        .name("signature".into())
        .spawn(move || {
            let result = run(&ws.cache_dir(), &app, &cancel, sources.as_deref());
            *guard(&app.state::<AppState>().signature) = None;
            let emitted = match result {
                Ok(done) => app.emit("signature://done", done),
                Err(e) => app.emit("signature://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da assinatura");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn signature_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.signature).as_ref() {
        t.cancel();
    }
}

/// Guarda o resultado da análise de áudio de uma faixa: assinatura e timbre. Faixa que falhou
/// também é marcada (vetor vazio), para não ser tentada de novo. `true` se a análise deu certo.
pub(crate) fn store(
    conn: &rusqlite::Connection,
    id: djpro_core::ids::TrackId,
    result: djpro_audio::Result<djpro_audio::AudioAnalysis>,
    now: i64,
) -> IpcResult<bool> {
    let (stored, timbre) = match result {
        Ok(a) => (
            Some(Computed {
                audio_hash: a.signature.audio_hash,
                fingerprint: a.signature.fingerprint,
                duration_ms: i64::try_from(a.signature.duration_ms).unwrap_or(i64::MAX),
            }),
            a.timbre.map(|v| djpro_analysis::timbre::encode(&v)),
        ),
        Err(_) => (None, None),
    };
    signature::save(conn, id, SIGNATURE_VERSION, stored.as_ref(), now)?;
    djpro_db::timbre::save(conn, id, TIMBRE_VERSION, timbre.as_deref())?;
    Ok(stored.is_some())
}

fn run(
    cache_dir: &std::path::Path,
    app: &AppHandle,
    cancel: &CancelToken,
    sources: Option<&[i64]>,
) -> IpcResult<SignatureDone> {
    let conn = djpro_db::open(cache_dir)?;
    let pending = signature::pending_in(&conn, SIGNATURE_VERSION, TIMBRE_VERSION, sources)?;
    let total = pending.len() as u64;
    let (tx, rx) = mpsc::channel();
    let (mut computed, mut failed, mut seen) = (0u64, 0u64, 0u64);

    std::thread::scope(|scope| -> IpcResult<()> {
        // A decodificação é a parte cara: roda em paralelo; o banco é escrito aqui, em série.
        scope.spawn(move || {
            pending.par_iter().for_each_with(tx, |tx, (id, path)| {
                if cancel.is_canceled() {
                    return;
                }
                let _ = tx.send((*id, djpro_audio::analyze_file(path)));
            });
        });
        for (id, result) in rx {
            let now = jiff::Timestamp::now().as_second();
            if store(&conn, id, result, now)? {
                computed += 1;
            } else {
                failed += 1;
            }
            seen += 1;
            if seen % 5 == 0 || seen == total {
                let _ = app.emit(
                    "signature://progress",
                    JobProgress {
                        done: seen,
                        total: Some(total),
                        stage_key: "job-signature".into(),
                    },
                );
            }
        }
        Ok(())
    })?;
    Ok(SignatureDone {
        computed,
        failed,
        canceled: cancel.is_canceled(),
    })
}
