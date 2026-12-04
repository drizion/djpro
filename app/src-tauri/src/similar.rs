//! Faixas parecidas (spec §7.6, similaridade básica): timbre (MFCC), BPM e tom, com os pesos
//! que o DJ escolhe. O vetor de timbre sai da análise de áudio (mesmo passe da assinatura).

use djpro_analysis::{
    similarity::{self, Candidate, Weights},
    timbre::{self, TIMBRE_VERSION},
};
use djpro_core::{
    ids::TrackId,
    keys::{Camelot, KeyRelation},
};
use djpro_db::query::{self, TrackRow};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{
    error::{IpcError, IpcResult},
    state::AppState,
};

/// Pesos vindos da UI (0 a 1 cada).
#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct WeightsDto {
    timbre: f32,
    bpm: f32,
    key: f32,
}

#[derive(Debug, Serialize)]
pub(crate) struct SimilarItem {
    row: TrackRow,
    /// 0 a 1.
    score: f32,
    timbre: f32,
    bpm: Option<f32>,
    /// `same`, `compatible` ou `clash`.
    key: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub(crate) struct SimilarResult {
    items: Vec<SimilarItem>,
    /// As faixas de referência têm timbre (senão é preciso analisar o áudio antes).
    analyzed: bool,
    /// Faixas com timbre / total.
    with_timbre: i64,
    total: i64,
}

const fn relation(r: KeyRelation) -> &'static str {
    match r {
        KeyRelation::Same => "same",
        KeyRelation::Compatible => "compatible",
        KeyRelation::Clash => "clash",
    }
}

/// As `limit` (até 50) faixas mais parecidas com as de `ids`.
#[tauri::command]
pub(crate) async fn similar_tracks(
    app: AppHandle,
    ids: Vec<TrackId>,
    weights: WeightsDto,
    limit: usize,
) -> IpcResult<SimilarResult> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with_db(|c| {
            let (with_timbre, total) = djpro_db::timbre::coverage(c, TIMBRE_VERSION)?;
            let stored = djpro_db::timbre::candidates(c, TIMBRE_VERSION)?;
            let cands: Vec<Candidate> = stored
                .iter()
                .map(|s| Candidate {
                    id: s.id.0,
                    vector: timbre::decode(&s.vector),
                    bpm: s.bpm,
                    key: s.key.as_deref().and_then(Camelot::parse),
                })
                .collect();
            let query: Vec<usize> = ids
                .iter()
                .filter_map(|id| cands.iter().position(|c| c.id == id.0))
                .collect();
            let analyzed = query.iter().any(|&i| !cands[i].vector.is_empty());
            let w = Weights {
                timbre: weights.timbre.clamp(0.0, 1.0),
                bpm: weights.bpm.clamp(0.0, 1.0),
                key: weights.key.clamp(0.0, 1.0),
            };
            let matches = similarity::rank(&cands, &query, &w, limit.clamp(1, 50));
            let found: Vec<TrackId> = matches.iter().map(|m| TrackId(cands[m.index].id)).collect();
            let rows = query::tracks_by_ids(c, &found)?;
            let items = matches
                .iter()
                .filter_map(|m| {
                    let id = cands[m.index].id;
                    let row = rows.iter().find(|r| r.id.0 == id)?.clone();
                    Some(SimilarItem {
                        row,
                        score: m.score,
                        timbre: m.timbre,
                        bpm: m.bpm,
                        key: m.key.map(relation),
                    })
                })
                .collect();
            Ok(SimilarResult {
                items,
                analyzed,
                with_timbre,
                total,
            })
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}
