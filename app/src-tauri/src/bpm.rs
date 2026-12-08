//! Módulo de BPM (spec §13): análise em segundo plano e sugestões. O módulo só **sugere**;
//! quem aplica é o usuário, aceitando uma a uma ou em lote ("confiança ≥ 90%"), e cada
//! aceitação entra no histórico com a origem `module:bpm`.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_analysis::bpm::{BPM_VERSION, BpmConfig};
use djpro_core::{
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    edit::Field,
    suggestions::{self, NewSuggestion, Pending},
};
use djpro_modules::{
    Module, TrackView, Value,
    builtin::bpm::{BpmModule, ID},
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    file_pipeline::{self, Loaded},
    library::{ChangeResult, change_result},
    state::{AppState, guard},
};

#[derive(Debug, Deserialize)]
pub(crate) struct BpmOptions {
    /// Só faixas sem BPM (o padrão); `false` analisa também as que já têm.
    only_missing: bool,
    /// Faixa de BPM aceita: decide a oitava (ex.: 160–180 para drum & bass).
    min_bpm: f64,
    max_bpm: f64,
    /// Só estas faixas. Quando informado, reanalisa mesmo as já analisadas.
    ids: Option<Vec<TrackId>>,
    /// Andamentos já recusados: a análise devolve um diferente deles (reanálise).
    #[serde(default)]
    exclude_bpm: Vec<f64>,
    /// BPMs favoritos do usuário (ajudam a decidir e viram alternativas).
    #[serde(default)]
    favorite_bpm: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct BpmDone {
    analyzed: u64,
    failed: u64,
    canceled: bool,
}

/// Inicia a análise. Retorna na hora; o andamento chega em `bpm://progress` e o fim em
/// `bpm://done` (ou `bpm://failed`).
#[tauri::command]
pub(crate) fn bpm_start(
    app: AppHandle,
    state: State<'_, AppState>,
    options: BpmOptions,
) -> IpcResult<()> {
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    if !(options.min_bpm >= 30.0 && options.max_bpm <= 320.0 && options.min_bpm < options.max_bpm) {
        return Err(IpcError {
            code: "invalid-value",
            detail: "faixa de BPM inválida".into(),
        });
    }
    let cancel = {
        let mut running = guard(&state.bpm);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    std::thread::Builder::new()
        .name("bpm".into())
        .spawn(move || {
            let result = run(&ws.cache_dir(), &app, &options, &cancel);
            *guard(&app.state::<AppState>().bpm) = None;
            let emitted = match result {
                Ok(done) => app.emit("bpm://done", done),
                Err(e) => app.emit("bpm://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da análise de BPM");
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
pub(crate) fn bpm_cancel(state: State<'_, AppState>) -> bool {
    guard(&state.bpm).as_ref().is_some_and(|t| {
        t.cancel();
        true
    })
}

/// Guarda a sugestão de BPM (e o beatgrid que veio com ela). `false` se o valor não é numérico.
pub(crate) fn save_suggestion(
    conn: &rusqlite::Connection,
    id: TrackId,
    s: &djpro_modules::Suggestion,
    now: i64,
) -> IpcResult<bool> {
    let Value::Number(n) = s.value else {
        return Ok(false);
    };
    let alternatives = serde_json::to_string(
        &s.alternatives
            .iter()
            .filter_map(|(v, c)| match v {
                Value::Number(n) => Some((*n, *c)),
                Value::Text(_) => None,
            })
            .collect::<Vec<_>>(),
    )
    .ok();
    suggestions::save(
        conn,
        id,
        &NewSuggestion {
            module: ID,
            version: BPM_VERSION,
            field: Field::Bpm,
            value_json: n.to_string(),
            confidence: s.confidence,
            alternatives_json: alternatives,
        },
        now,
    )?;
    if let Some(d) = &s.details {
        suggestions::save_artifact(conn, id, ID, BPM_VERSION, "beatgrid", d.as_bytes())?;
    }
    Ok(true)
}

/// O módulo de BPM com a faixa de andamento e os favoritos do DJ.
pub(crate) fn module_for(
    min_bpm: f64,
    max_bpm: f64,
    exclude: Vec<f64>,
    favorites: &[f64],
) -> BpmModule {
    BpmModule {
        config: BpmConfig { min_bpm, max_bpm },
        exclude,
        favorites: favorites
            .iter()
            .copied()
            .filter(|b| (30.0..=320.0).contains(b))
            .collect(),
    }
}

/// Decodifica a faixa e roda o módulo. `None` se não deu (curta demais, ilegível).
pub(crate) fn analyze_file(
    module: &BpmModule,
    path: &std::path::Path,
) -> Option<(Vec<djpro_modules::Suggestion>, u32)> {
    let mut pcm: Vec<f32> = Vec::new();
    let rate = djpro_audio::decode_mono(path, |block, _| pcm.extend_from_slice(block)).ok()?;
    analyze_pcm(module, &pcm, rate)
}

/// Como [`analyze_file`], mas a partir da faixa já lida para a memória (spec §13.5).
pub(crate) fn analyze_loaded(
    module: &BpmModule,
    job: Loaded,
) -> Option<(Vec<djpro_modules::Suggestion>, u32)> {
    let mut pcm: Vec<f32> = Vec::new();
    let rate = job
        .decode_mono(|block, _| pcm.extend_from_slice(block))
        .ok()?;
    analyze_pcm(module, &pcm, rate)
}

fn analyze_pcm(
    module: &BpmModule,
    pcm: &[f32],
    rate: u32,
) -> Option<(Vec<djpro_modules::Suggestion>, u32)> {
    let view = TrackView {
        pcm_mono: Some(pcm),
        sample_rate: rate,
        ..TrackView::default()
    };
    module.analyze(&view).ok().map(|s| (s, rate))
}

fn run(
    cache_dir: &std::path::Path,
    app: &AppHandle,
    options: &BpmOptions,
    cancel: &CancelToken,
) -> IpcResult<BpmDone> {
    let conn = djpro_db::open(cache_dir)?;
    let explicit = options.ids.is_some();
    let todo = suggestions::to_analyze(
        &conn,
        ID,
        BPM_VERSION,
        options.only_missing.then_some(Field::Bpm),
        options.ids.as_deref(),
        !explicit,
    )?;
    let total = todo.len() as u64;
    let module = module_for(
        options.min_bpm,
        options.max_bpm,
        options.exclude_bpm.clone(),
        &options.favorite_bpm,
    );

    let mut todo = todo;
    let plan = file_pipeline::plan(&mut todo);
    let (mut analyzed, mut failed, mut seen) = (0u64, 0u64, 0u64);
    file_pipeline::run(
        &todo,
        cancel,
        plan.workers,
        plan.readers,
        "bpm",
        |job| analyze_loaded(&module, job),
        |id, result| {
            let now = jiff::Timestamp::now().as_second();
            match result.and_then(|(s, _)| s.into_iter().next()) {
                Some(s) => {
                    if save_suggestion(&conn, id, &s, now)? {
                        analyzed += 1;
                    }
                }
                None => failed += 1,
            }
            seen += 1;
            if seen % 3 == 0 || seen == total {
                let _ = app.emit(
                    "bpm://progress",
                    JobProgress {
                        done: seen,
                        total: Some(total),
                        stage_key: "job-bpm".into(),
                    },
                );
            }
            Ok(())
        },
    )?;
    Ok(BpmDone {
        analyzed,
        failed,
        canceled: cancel.is_canceled(),
    })
}

/// Sugestões pendentes de um campo (`bpm`), com confiança mínima e, se pedido, só destas faixas.
#[tauri::command]
pub(crate) fn suggestions_list(
    state: State<'_, AppState>,
    field: Field,
    min_confidence: f64,
    ids: Option<Vec<TrackId>>,
) -> IpcResult<Vec<Pending>> {
    state.with_db(|c| suggestions::pending(c, field, min_confidence, ids.as_deref()))
}

/// Aceita sugestões: aplica o valor nas faixas (uma ação do histórico, desfazível).
/// `value` troca o valor sugerido (ex.: o dobro do BPM).
#[tauri::command]
pub(crate) fn suggestions_accept(
    state: State<'_, AppState>,
    ids: Vec<i64>,
    value: Option<String>,
    confirm: Option<bool>,
) -> IpcResult<ChangeResult> {
    let now = jiff::Timestamp::now().as_second();
    state.with_db(|c| {
        let a = suggestions::accept_with(c, &ids, value.as_deref(), confirm.unwrap_or(false), now)?;
        change_result(c, a)
    })
}

/// Recusa sugestões numa ação do histórico (desfazível).
#[tauri::command]
pub(crate) fn suggestions_reject(
    state: State<'_, AppState>,
    ids: Vec<i64>,
) -> IpcResult<ChangeResult> {
    let now = jiff::Timestamp::now().as_second();
    state.with_db(|c| {
        let a = suggestions::reject_recorded(c, &ids, now)?;
        change_result(c, a)
    })
}
