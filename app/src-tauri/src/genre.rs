//! Sugestão de gênero (spec §13.3): vizinhos mais próximos entre as faixas que o DJ já
//! classificou ([`djpro_analysis::genre`]). Refaz todas as sugestões pendentes a cada pedido,
//! porque cada faixa classificada muda o modelo. Valores recusados não voltam.

use std::collections::HashSet;

use djpro_analysis::{
    genre::{GENRE_VERSION, Labeled, MIN_PER_GENRE, Model},
    timbre::{self, TIMBRE_VERSION},
};
use djpro_core::{history::Origin, ids::TrackId};
use djpro_db::{
    edit::Field,
    genre_state,
    suggestions::{self, NewSuggestion},
};
use rayon::prelude::*;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{
    error::{IpcError, IpcResult},
    library::{ChangeResult, change_result},
    state::AppState,
};

/// Id do módulo (banco, histórico).
const ID: &str = "genre";

/// Confiança mínima para sugerir trocar um gênero ainda não confirmado por outro.
pub(crate) const SWAP_MIN_CONFIDENCE: f32 = 0.75;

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
    /// Dessas, quantas são troca sugerida para um gênero ainda não confirmado.
    swaps: usize,
    /// Faixas sem gênero que ainda não têm o áudio analisado (precisam do timbre).
    not_analyzed: usize,
    /// O modelo não tem o mínimo (2 gêneros com 3 faixas analisadas).
    not_enough: bool,
}

/// "Está certo": o gênero atual das faixas passa a ser confirmado e a ensinar o módulo
/// (spec §11.2.2). Uma ação do histórico, desfazível.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // o Tauri entrega os argumentos por valor
pub(crate) fn genre_confirm(
    state: tauri::State<'_, AppState>,
    ids: Vec<TrackId>,
    origin: Option<String>,
    screen: Option<String>,
) -> IpcResult<ChangeResult> {
    let origin = origin_from(origin.as_deref());
    state.with_db(|c| {
        let a = genre_state::confirm(c, &ids, &origin, screen.as_deref(), now())?;
        change_result(c, a)
    })
}

/// "Errado / amplo demais": o gênero fica duvidoso e deixa de ensinar o módulo até ser
/// corrigido (spec §11.2.2).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // o Tauri entrega os argumentos por valor
pub(crate) fn genre_doubt(
    state: tauri::State<'_, AppState>,
    ids: Vec<TrackId>,
    origin: Option<String>,
    screen: Option<String>,
) -> IpcResult<ChangeResult> {
    let origin = origin_from(origin.as_deref());
    state.with_db(|c| {
        let a = genre_state::doubt(c, &ids, &origin, screen.as_deref(), now())?;
        change_result(c, a)
    })
}

/// Faixas que ensinam o modelo: só as de gênero **confirmado pelo DJ** e com timbre (spec
/// §11.2.1). O que veio das tags, de importações ou de aceites em lote não conta. Devolve os
/// nomes dos gêneros (o índice é o que o modelo usa) e os exemplos.
pub(crate) fn training_set(
    stored: &[djpro_db::timbre::Candidate],
    vectors: &[Vec<f32>],
) -> (Vec<String>, Vec<Labeled>) {
    let mut names: Vec<String> = Vec::new();
    let mut labeled = Vec::new();
    for (s, v) in stored.iter().zip(vectors) {
        if !s.genre_state.trains() {
            continue;
        }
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
            tag: s.id.0,
        });
    }
    (names, labeled)
}

/// Pares (faixa, gênero em minúsculas) que o DJ recusou numa sugestão ou trocou por outro
/// gênero: o módulo não os sugere de volta (§11.2.1).
pub(crate) fn rejected_set(
    c: &rusqlite::Connection,
) -> Result<HashSet<(i64, String)>, djpro_db::Error> {
    Ok(suggestions::rejected(c, ID, Field::Genre)?
        .into_iter()
        .map(|(t, v)| (t.0, v.to_lowercase()))
        .chain(
            genre_state::rejected(c)?
                .into_iter()
                .map(|(t, v)| (t.0, v.to_lowercase())),
        )
        .collect())
}

fn origin_from(origin: Option<&str>) -> Origin {
    match origin {
        Some("garimpo") => Origin::Garimpo,
        _ => Origin::User,
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Recalcula as sugestões de gênero das faixas sem gênero e as trocas dos ainda não confirmados.
#[tauri::command]
pub(crate) async fn genre_suggest(app: AppHandle) -> IpcResult<GenreReport> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with_db(|c| {
            let stored = djpro_db::timbre::candidates(c, TIMBRE_VERSION)?;
            let vectors: Vec<Vec<f32>> = stored.iter().map(|s| timbre::decode(&s.vector)).collect();
            let (names, labeled) = training_set(&stored, &vectors);
            // Recebem sugestão as faixas sem gênero e as com gênero ainda não confirmado (que
            // podem ganhar uma sugestão de troca, se o modelo discordar com folga).
            let unlabeled: Vec<usize> = (0..stored.len())
                .filter(|&i| stored[i].genre.is_none() || !stored[i].genre_state.trains())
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
                    swaps: 0,
                    not_analyzed,
                    not_enough: true,
                });
            };
            let mut per_genre = vec![0usize; names.len()];
            for l in &labeled {
                per_genre[l.genre] += 1;
            }
            let genres = per_genre.iter().filter(|&&n| n >= MIN_PER_GENRE).count();
            // Recusado numa sugestão, ou trocado por outro gênero pelo DJ: não volta (§11.2.1).
            let rejected = rejected_set(c)?;
            let guesses: Vec<(TrackId, djpro_analysis::genre::Guess)> = unlabeled
                .par_iter()
                .filter_map(|&i| {
                    let g = model.guess(&vectors[i], stored[i].bpm)?;
                    Some((stored[i].id, g))
                })
                .collect();
            let now = jiff::Timestamp::now().as_second();
            let tx = c.transaction()?;
            let current: std::collections::HashMap<i64, String> = stored
                .iter()
                .filter_map(|s| Some((s.id.0, s.genre.as_deref()?.to_lowercase())))
                .collect();
            let (mut suggested, mut swaps) = (0, 0);
            for (id, g) in guesses {
                // O primeiro palpite que o DJ ainda não recusou para esta faixa.
                let mut options = std::iter::once((g.genre, g.confidence))
                    .chain(g.alternatives.iter().copied())
                    .filter(|(gi, _)| !rejected.contains(&(id.0, names[*gi].to_lowercase())));
                let Some((best, confidence)) = options.next() else {
                    continue;
                };
                // Faixa que já tem gênero (não confirmado): só sugere trocar se o modelo discorda
                // com folga; concordar não gera nada (o DJ confirma pela faixa).
                if let Some(now_genre) = current.get(&id.0) {
                    if *now_genre == names[best].to_lowercase() || confidence < SWAP_MIN_CONFIDENCE
                    {
                        continue;
                    }
                    swaps += 1;
                }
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
                swaps,
                not_analyzed,
                not_enough: false,
            })
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

#[cfg(test)]
mod tests {
    use djpro_db::{genre_state::GenreState, timbre::Candidate};

    use super::*;

    fn cand(id: i64, genre: Option<&str>, state: GenreState) -> Candidate {
        Candidate {
            id: TrackId(id),
            vector: Vec::new(),
            bpm: Some(128.0),
            key: None,
            genre: genre.map(Into::into),
            genre_state: state,
        }
    }

    #[test]
    fn only_confirmed_genres_with_timbre_train_the_model() {
        let stored = vec![
            cand(1, Some("Funk"), GenreState::Confirmed),
            cand(2, Some("Eletrônica"), GenreState::File),
            cand(3, Some("House"), GenreState::Unreviewed),
            cand(4, Some("Techno"), GenreState::Doubtful),
            cand(5, Some("Funk"), GenreState::Confirmed),
            cand(6, Some("House"), GenreState::Confirmed),
            cand(7, None, GenreState::Confirmed),
        ];
        // A faixa 6 não tem timbre (vetor vazio): fica de fora mesmo confirmada.
        let vectors = vec![
            vec![1.0],
            vec![1.0],
            vec![1.0],
            vec![1.0],
            vec![2.0],
            vec![],
            vec![1.0],
        ];
        let (names, labeled) = training_set(&stored, &vectors);
        assert_eq!(names, ["Funk"]);
        assert_eq!(labeled.len(), 2);
    }
}
