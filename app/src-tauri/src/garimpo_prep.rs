//! Preparo do Garimpo (spec §12): enquanto o DJ ouve uma faixa, as próximas já ganham a sugestão
//! de gênero (spec §13.3) e, se faltar, a de BPM (spec §13), para ela estar na tela quando ele
//! chegar. Nada é aplicado: o preparo só deixa **sugestões pendentes**, como os botões
//! "Sugerir gêneros" e "Detectar BPM", e aceitar passa pelo caminho de sempre (histórico, Ctrl+Z).
//!
//! O palpite de gênero é barato (vizinhos mais próximos, em memória) e é refeito a cada chamada,
//! com o modelo do último treino. O que custa é decodificar o áudio: o timbre de uma faixa nova e
//! o BPM. Os dois rodam só uma vez por faixa, com leitores limitados pelo tipo de disco
//! (o timbre fica guardado).

use djpro_analysis::{
    bpm::BPM_VERSION,
    genre::GENRE_VERSION,
    timbre::{self, TIMBRE_VERSION},
};
use djpro_core::ids::TrackId;
use djpro_db::{
    edit::Field,
    genre_state::GenreState,
    query,
    suggestions::{self, NewSuggestion},
    timbre as timbre_db,
};
use djpro_modules::builtin::bpm::ID as BPM_ID;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{
    bpm,
    commands::lock,
    error::{IpcError, IpcResult},
    genre::rejected_set,
    genre_train::{cached_or_fit, guess_for},
    signature,
    state::AppState,
    workers::{self, DiskClass},
};

/// Id do módulo de gênero nas sugestões.
const GENRE_ID: &str = "genre";

/// Faixa de andamento e favoritos do DJ, para o BPM decidir a oitava.
#[derive(Debug, Deserialize)]
pub(crate) struct BpmPrep {
    /// Faixas a analisar (as que já têm BPM ou sugestão são puladas).
    ids: Vec<TrackId>,
    min: f64,
    max: f64,
    #[serde(default)]
    favorites: Vec<f64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct PrepOptions {
    /// Faixas que ganham sugestão de gênero (calcula o timbre das que ainda não têm).
    #[serde(default)]
    genre: Vec<TrackId>,
    /// Sugestão de BPM para faixas sem BPM e sem sugestão.
    bpm: Option<BpmPrep>,
}

#[derive(Debug, Default, Serialize)]
pub(crate) struct PrepResult {
    /// Faixas cujo timbre foi calculado agora.
    timbre: usize,
    /// Sugestões de BPM novas.
    bpm: usize,
    /// Faixas com sugestão de gênero depois do preparo.
    genre: usize,
}

/// Prepara as sugestões das faixas pedidas. Idempotente: repetir só refaz o palpite de gênero.
#[tauri::command]
pub(crate) async fn garimpo_prepare(app: AppHandle, options: PrepOptions) -> IpcResult<PrepResult> {
    tauri::async_runtime::spawn_blocking(move || prepare(&app, &options))
        .await
        .map_err(|e| IpcError::internal(&e.to_string()))?
}

fn prepare(app: &AppHandle, o: &PrepOptions) -> IpcResult<PrepResult> {
    let state = app.state::<AppState>();
    let ws = lock(&state).clone().ok_or_else(IpcError::no_workspace)?;
    let conn = djpro_db::open(&ws.cache_dir())?;
    let mut out = PrepResult::default();

    // 1. O que precisa de áudio: timbre (gênero) e BPM, com leitores limitados pelo disco.
    let need_timbre = timbre_db::missing(&conn, &o.genre, TIMBRE_VERSION)?;
    let need_bpm = match &o.bpm {
        Some(b) => suggestions::to_analyze(
            &conn,
            BPM_ID,
            BPM_VERSION,
            Some(Field::Bpm),
            Some(&b.ids),
            true,
        )?,
        None => Vec::new(),
    };
    let module = o
        .bpm
        .as_ref()
        .map(|b| bpm::module_for(b.min, b.max, Vec::new(), &b.favorites));
    // Leitores conforme o disco (spec §13.2): em HD/USB/desconhecido é um arquivo por vez, porque a
    // faixa atual toca do mesmo disco e várias leituras simultâneas travam a reprodução; em SSD,
    // de 1 a 4. Timbre e BPM usam o mesmo limite, um depois do outro.
    let class = need_timbre
        .first()
        .or_else(|| need_bpm.first())
        .map_or(DiskClass::Slow, |(_, p)| workers::disk_class(p));
    let readers = workers::readers_for(class, workers::worker_count());
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(readers)
        .thread_name(|i| format!("garimpo-leitor-{i}"))
        .build()
        .map_err(|e| IpcError::internal(&e.to_string()))?;
    let (audio, tempos) = pool.install(|| {
        let audio: Vec<_> = need_timbre
            .par_iter()
            .map(|(id, path)| (*id, djpro_audio::analyze_file(path)))
            .collect();
        let tempos: Vec<_> = match &module {
            Some(module) => need_bpm
                .par_iter()
                .map(|(id, path)| {
                    let s = bpm::analyze_file(module, path).and_then(|(s, _)| s.into_iter().next());
                    (*id, s)
                })
                .collect(),
            None => Vec::new(),
        };
        (audio, tempos)
    });
    let now = jiff::Timestamp::now().as_second();
    for (id, result) in audio {
        signature::store(&conn, id, result, now)?;
        out.timbre += 1;
    }
    for (id, s) in tempos {
        if let Some(s) = s
            && bpm::save_suggestion(&conn, id, &s, now)?
        {
            out.bpm += 1;
        }
    }

    // 2. Gênero: o palpite sai do modelo guardado e é refeito sempre (é barato).
    if !o.genre.is_empty() {
        out.genre = suggest_genres(&state, &conn, &o.genre, now)?;
    }
    Ok(out)
}

/// Deixa a sugestão de gênero de cada faixa: sem gênero, o palpite; com gênero ainda não
/// confirmado, só se o modelo discordar com folga; confirmado, nenhuma. Devolve quantas ficaram.
fn suggest_genres(
    state: &AppState,
    conn: &rusqlite::Connection,
    ids: &[TrackId],
    now: i64,
) -> IpcResult<usize> {
    let model = cached_or_fit(state, conn)?;
    let rejected = rejected_set(conn)?;
    let mut kept = 0;
    for row in query::tracks_by_ids(conn, ids)? {
        let guess = if row.genre.is_some() && row.genre_state == GenreState::Confirmed {
            None
        } else {
            timbre_db::vector_of(conn, row.id, TIMBRE_VERSION)?
                .and_then(|bytes| {
                    guess_for(
                        &model,
                        &timbre::decode(&bytes),
                        row.bpm,
                        &rejected,
                        row.id.0,
                    )
                })
                .filter(|g| row.genre.is_none() || model.diverges(row.genre.as_deref(), g))
        };
        let Some(g) = guess else {
            suggestions::clear_pending_for(conn, GENRE_ID, Field::Genre, &[row.id])?;
            continue;
        };
        suggestions::save(
            conn,
            row.id,
            &NewSuggestion {
                module: GENRE_ID,
                version: GENRE_VERSION,
                field: Field::Genre,
                value_json: serde_json::to_string(&g.genre).unwrap_or_default(),
                confidence: g.confidence,
                alternatives_json: serde_json::to_string(&g.alternatives).ok(),
            },
            now,
        )?;
        kept += 1;
    }
    Ok(kept)
}
