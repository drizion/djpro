//! Sugestão de gênero (spec §13.3): vizinhos mais próximos entre as faixas que o DJ já
//! classificou ([`djpro_analysis::genre`]). Refaz todas as sugestões pendentes a cada pedido,
//! porque cada faixa classificada muda o modelo. Valores recusados não voltam.

use std::collections::HashSet;

use djpro_analysis::{
    genre::{GENRE_VERSION, Labeled, MIN_PER_GENRE, Model},
    timbre::{self, TIMBRE_VERSION},
};
use djpro_core::ids::TrackId;
use djpro_db::{
    edit::Field,
    suggestions::{self, NewSuggestion},
};
use rayon::prelude::*;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{
    error::{IpcError, IpcResult},
    state::AppState,
};

/// Id do módulo (banco, histórico).
const ID: &str = "genre";

#[derive(Debug, Serialize)]
pub(crate) struct GenreReport {
    /// Faixas que ganharam sugestão.
    suggested: usize,
    /// Faixas classificadas que o modelo usou.
    learned: usize,
    /// Gêneros que podem ser sugeridos (com ao menos 3 faixas analisadas).
    genres: usize,
    /// Acerto estimado nas faixas já classificadas (0 a 1).
    accuracy: f32,
    /// Faixas sem gênero que ainda não têm o áudio analisado (precisam do timbre).
    not_analyzed: usize,
    /// O modelo não tem o mínimo (2 gêneros com 3 faixas analisadas).
    not_enough: bool,
}

/// Recalcula as sugestões de gênero das faixas sem gênero.
#[tauri::command]
pub(crate) async fn genre_suggest(app: AppHandle) -> IpcResult<GenreReport> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with_db(|c| {
            let stored = djpro_db::timbre::candidates(c, TIMBRE_VERSION)?;
            let vectors: Vec<Vec<f32>> = stored.iter().map(|s| timbre::decode(&s.vector)).collect();
            let mut names: Vec<String> = Vec::new();
            let mut labeled = Vec::new();
            for (s, v) in stored.iter().zip(&vectors) {
                let Some(g) = s.genre.as_deref().filter(|_| !v.is_empty()) else {
                    continue;
                };
                let genre = names.iter().position(|n| n == g).unwrap_or_else(|| {
                    names.push(g.to_owned());
                    names.len() - 1
                });
                labeled.push(Labeled {
                    vector: v.clone(),
                    bpm: s.bpm,
                    genre,
                });
            }
            let unlabeled: Vec<usize> = (0..stored.len())
                .filter(|&i| stored[i].genre.is_none())
                .collect();
            let not_analyzed = unlabeled.iter().filter(|&&i| vectors[i].is_empty()).count();
            let library: Vec<&[f32]> = vectors.iter().map(Vec::as_slice).collect();
            suggestions::clear_pending(c, ID)?;
            let Some(model) = Model::fit(&labeled, &library) else {
                return Ok(GenreReport {
                    suggested: 0,
                    learned: labeled.len(),
                    genres: 0,
                    accuracy: 0.0,
                    not_analyzed,
                    not_enough: true,
                });
            };
            let mut per_genre = vec![0usize; names.len()];
            for l in &labeled {
                per_genre[l.genre] += 1;
            }
            let genres = per_genre.iter().filter(|&&n| n >= MIN_PER_GENRE).count();
            let rejected: HashSet<(i64, String)> = suggestions::rejected(c, ID, Field::Genre)?
                .into_iter()
                .map(|(t, v)| (t.0, v))
                .collect();
            let guesses: Vec<(TrackId, djpro_analysis::genre::Guess)> = unlabeled
                .par_iter()
                .filter_map(|&i| {
                    let g = model.guess(&vectors[i], stored[i].bpm)?;
                    Some((stored[i].id, g))
                })
                .collect();
            let now = jiff::Timestamp::now().as_second();
            let tx = c.transaction()?;
            let mut suggested = 0;
            for (id, g) in guesses {
                // O primeiro palpite que o DJ ainda não recusou para esta faixa.
                let mut options = std::iter::once((g.genre, g.confidence))
                    .chain(g.alternatives.iter().copied())
                    .filter(|(gi, _)| !rejected.contains(&(id.0, names[*gi].clone())));
                let Some((best, confidence)) = options.next() else {
                    continue;
                };
                let alternatives: Vec<(&str, f32)> =
                    options.map(|(gi, c)| (names[gi].as_str(), c)).collect();
                suggestions::save(
                    &tx,
                    id,
                    &NewSuggestion {
                        module: ID,
                        version: GENRE_VERSION,
                        field: Field::Genre,
                        value_json: serde_json::to_string(&names[best]).unwrap_or_default(),
                        confidence,
                        alternatives_json: serde_json::to_string(&alternatives).ok(),
                    },
                    now,
                )?;
                suggested += 1;
            }
            tx.commit()?;
            Ok(GenreReport {
                suggested,
                learned: model.size(),
                genres,
                accuracy: model.self_check(300),
                not_analyzed,
                not_enough: false,
            })
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}
