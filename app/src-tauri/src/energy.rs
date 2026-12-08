//! Loudness, energia e drop (spec §13.3): uma decodificação por faixa, em segundo plano.
//!
//! - **LUFS** é medida, não opinião: entra direto na faixa, numa única ação do histórico com a
//!   origem `module:loudness` (dá para desfazer tudo com um Ctrl+Z).
//! - **Energia** é uma sugestão, como o BPM e o tom: o DJ aceita uma a uma ou em lote.
//! - **Drop** vira artefato da análise (`drop`), usado como ponto de prévia no Garimpo.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_analysis::{
    energy::{self, ENERGY_VERSION},
    loudness::{Loudness, LoudnessMeter},
};
use djpro_core::{
    history::Origin,
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    edit::{self, Edit, Field},
    suggestions::{self, NewSuggestion},
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    state::{AppState, guard},
};

/// Id do módulo (banco, histórico, i18n).
const ID: &str = "energy";

#[derive(Debug, Deserialize)]
pub(crate) struct EnergyOptions {
    /// Só faixas sem energia (o padrão).
    only_missing: bool,
    /// Só estas faixas, reanalisando.
    ids: Option<Vec<TrackId>>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct EnergyDone {
    analyzed: u64,
    failed: u64,
    canceled: bool,
    /// A ação com os LUFS medidos (para desfazer pelo aviso).
    action: Option<i64>,
}

/// Inicia a análise. O andamento chega em `energy://progress` e o fim em `energy://done` (ou
/// `energy://failed`).
#[tauri::command]
pub(crate) fn energy_start(
    app: AppHandle,
    state: State<'_, AppState>,
    options: EnergyOptions,
) -> IpcResult<()> {
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    let cancel = {
        let mut running = guard(&state.energy);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    std::thread::Builder::new()
        .name("energy".into())
        .spawn(move || {
            let result = run(&ws.cache_dir(), &app, &options, &cancel);
            *guard(&app.state::<AppState>().energy) = None;
            let emitted = match result {
                Ok(done) => app.emit("energy://done", done),
                Err(e) => app.emit("energy://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da análise de energia");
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
pub(crate) fn energy_cancel(state: State<'_, AppState>) -> bool {
    guard(&state.energy).as_ref().is_some_and(|t| {
        t.cancel();
        true
    })
}

/// Decodifica (estéreo, taxa original) e mede. `None` se não deu.
fn measure(path: &std::path::Path) -> Option<Loudness> {
    let mut meter: Option<LoudnessMeter> = None;
    djpro_audio::decode_interleaved(path, |s, channels, rate| {
        meter
            .get_or_insert_with(|| LoudnessMeter::new(rate, channels))
            .push(s);
    })
    .ok()?;
    meter?.finish()
}

/// Guarda a sugestão de energia e o artefato do drop.
fn save_energy(
    conn: &rusqlite::Connection,
    id: TrackId,
    l: &Loudness,
    now: i64,
) -> Result<(), djpro_db::Error> {
    let Some(e) = energy::analyze(l) else {
        return Ok(());
    };
    // Nota subjetiva: a confiança fica no meio, para o DJ conferir.
    let confidence = if e.clear_drop { 0.7 } else { 0.6 };
    suggestions::save(
        conn,
        id,
        &NewSuggestion {
            module: ID,
            version: ENERGY_VERSION,
            field: Field::Energy,
            value_json: e.level.to_string(),
            confidence,
            alternatives_json: None,
        },
        now,
    )?;
    let details = serde_json::json!({
        "drop_ms": e.drop_ms,
        "clear": e.clear_drop,
        "loudness": e.loudness,
        "punch": e.punch,
        "sustain": e.sustain,
        "peak_db": l.peak_db,
    });
    suggestions::save_artifact(
        conn,
        id,
        ID,
        ENERGY_VERSION,
        "drop",
        details.to_string().as_bytes(),
    )
}

fn run(
    cache_dir: &std::path::Path,
    app: &AppHandle,
    options: &EnergyOptions,
    cancel: &CancelToken,
) -> IpcResult<EnergyDone> {
    let mut conn = djpro_db::open(cache_dir)?;
    let explicit = options.ids.is_some();
    let todo = suggestions::to_analyze(
        &conn,
        ID,
        ENERGY_VERSION,
        options.only_missing.then_some(Field::Energy),
        options.ids.as_deref(),
        !explicit,
    )?;
    let total = todo.len() as u64;
    let (tx, rx) = std::sync::mpsc::channel();
    let (mut analyzed, mut failed, mut seen) = (0u64, 0u64, 0u64);
    let mut lufs: Vec<(TrackId, Vec<Edit>)> = Vec::new();
    std::thread::scope(|scope| -> IpcResult<()> {
        scope.spawn(|| {
            todo.par_iter().for_each_with(tx, |tx, (id, path)| {
                if cancel.is_canceled() {
                    return;
                }
                let _ = tx.send((*id, measure(path)));
            });
        });
        for (id, result) in rx {
            let now = jiff::Timestamp::now().as_second();
            match result {
                Some(l) => {
                    lufs.push((
                        id,
                        vec![Edit {
                            field: Field::Lufs,
                            value: Some(format!("{:.1}", l.integrated)),
                        }],
                    ));
                    save_energy(&conn, id, &l, now)?;
                    analyzed += 1;
                }
                None => failed += 1,
            }
            seen += 1;
            if seen % 3 == 0 || seen == total {
                let _ = app.emit(
                    "energy://progress",
                    JobProgress {
                        done: seen,
                        total: Some(total),
                        stage_key: "job-energy".into(),
                    },
                );
            }
        }
        Ok(())
    })?;
    // Uma ação só para todos os LUFS medidos (mesmo se cancelou no meio).
    let action = if lufs.is_empty() {
        None
    } else {
        edit::apply_each(
            &mut conn,
            &lufs,
            "history-loudness",
            &Origin::Module("loudness".into()),
            Some("library"),
            jiff::Timestamp::now().as_second(),
        )?
        .map(|a| a.id.0)
    };
    Ok(EnergyDone {
        analyzed,
        failed,
        canceled: cancel.is_canceled(),
        action,
    })
}

/// Ponto do drop da faixa (ms), se já analisada.
#[tauri::command]
pub(crate) fn track_drop(state: State<'_, AppState>, id: TrackId) -> IpcResult<Option<i64>> {
    state.with_db(|c| {
        let raw = suggestions::artifact(c, id, ID, "drop")?;
        Ok(raw
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v.get("drop_ms").and_then(serde_json::Value::as_i64)))
    })
}
