//! Módulo de tom (spec §13.3): análise em segundo plano e sugestões em Camelot (`8A`). Como o
//! BPM, só **sugere**; aceitar entra no histórico com a origem `module:key`.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_analysis::key::KEY_VERSION;
use djpro_core::{
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    edit::Field,
    suggestions::{self, NewSuggestion},
};
use djpro_modules::{
    Module, TrackView, Value,
    builtin::key::{ID, KeyModule},
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    file_pipeline,
    state::{AppState, guard},
};

#[derive(Debug, Deserialize)]
pub(crate) struct KeyOptions {
    /// Só faixas sem tom (o padrão); `false` analisa também as que já têm.
    only_missing: bool,
    /// Só estas faixas. Quando informado, reanalisa mesmo as já analisadas.
    ids: Option<Vec<TrackId>>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct KeyDone {
    analyzed: u64,
    failed: u64,
    canceled: bool,
}

/// Inicia a análise. Retorna na hora; o andamento chega em `key://progress` e o fim em
/// `key://done` (ou `key://failed`).
#[tauri::command]
pub(crate) fn key_start(
    app: AppHandle,
    state: State<'_, AppState>,
    options: KeyOptions,
) -> IpcResult<()> {
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    let cancel = {
        let mut running = guard(&state.key);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    std::thread::Builder::new()
        .name("key".into())
        .spawn(move || {
            let result = run(&ws.cache_dir(), &app, &options, &cancel);
            *guard(&app.state::<AppState>().key) = None;
            let emitted = match result {
                Ok(done) => app.emit("key://done", done),
                Err(e) => app.emit("key://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da análise de tom");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

/// Pede para parar. Devolve `false` quando não havia análise rodando (a interface então se corrige).
#[tauri::command]
pub(crate) fn key_cancel(state: State<'_, AppState>) -> bool {
    guard(&state.key).as_ref().is_some_and(|t| {
        t.cancel();
        true
    })
}

/// Decodifica a faixa e roda o módulo. `None` se não deu (curta demais, ilegível).
/// Decodifica a faixa (já lida para a memória, spec §13.5) e roda o módulo. `None` se não deu
/// (curta demais, ilegível).
pub(crate) fn analyze_loaded(job: file_pipeline::Loaded) -> Option<djpro_modules::Suggestion> {
    let mut pcm: Vec<f32> = Vec::new();
    let rate = job
        .decode_mono(|block, _| pcm.extend_from_slice(block))
        .ok()?;
    analyze_pcm(&pcm, rate)
}

fn analyze_pcm(pcm: &[f32], rate: u32) -> Option<djpro_modules::Suggestion> {
    let view = TrackView {
        pcm_mono: Some(pcm),
        sample_rate: rate,
        ..TrackView::default()
    };
    KeyModule.analyze(&view).ok()?.into_iter().next()
}

fn text(v: &Value) -> Option<&str> {
    match v {
        Value::Text(t) => Some(t),
        Value::Number(_) => None,
    }
}

fn run(
    cache_dir: &std::path::Path,
    app: &AppHandle,
    options: &KeyOptions,
    cancel: &CancelToken,
) -> IpcResult<KeyDone> {
    let conn = djpro_db::open(cache_dir)?;
    let explicit = options.ids.is_some();
    let todo = suggestions::to_analyze(
        &conn,
        ID,
        KEY_VERSION,
        options.only_missing.then_some(Field::Key),
        options.ids.as_deref(),
        !explicit,
    )?;
    let total = todo.len() as u64;
    let (mut analyzed, mut failed, mut seen) = (0u64, 0u64, 0u64);
    let mut todo = todo;
    let plan = file_pipeline::plan(&mut todo);
    file_pipeline::run(
        &todo,
        cancel,
        plan.workers,
        plan.readers,
        "tom",
        analyze_loaded,
        |id, result| {
            let now = jiff::Timestamp::now().as_second();
            match result.as_ref().and_then(|s| text(&s.value).map(|k| (s, k))) {
                Some((s, key)) => {
                    let alternatives = serde_json::to_string(
                        &s.alternatives
                            .iter()
                            .filter_map(|(v, c)| text(v).map(|t| (t, *c)))
                            .collect::<Vec<_>>(),
                    )
                    .ok();
                    suggestions::save(
                        &conn,
                        id,
                        &NewSuggestion {
                            module: ID,
                            version: KEY_VERSION,
                            field: Field::Key,
                            value_json: serde_json::to_string(key).unwrap_or_default(),
                            confidence: s.confidence,
                            alternatives_json: alternatives,
                        },
                        now,
                    )?;
                    if let Some(d) = &s.details {
                        suggestions::save_artifact(
                            &conn,
                            id,
                            ID,
                            KEY_VERSION,
                            "chroma",
                            d.as_bytes(),
                        )?;
                    }
                    analyzed += 1;
                }
                None => failed += 1,
            }
            seen += 1;
            if seen % 3 == 0 || seen == total {
                let _ = app.emit(
                    "key://progress",
                    JobProgress {
                        done: seen,
                        total: Some(total),
                        stage_key: "job-key".into(),
                    },
                );
            }
            Ok(())
        },
    )?;
    Ok(KeyDone {
        analyzed,
        failed,
        canceled: cancel.is_canceled(),
    })
}
