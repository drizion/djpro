//! Treinar gênero e Revisar gêneros (spec §11.2.3 e §11.2.4).
//!
//! O modelo (kNN, [`djpro_analysis::genre`]) aprende só com o gênero **confirmado** pelo DJ. Este
//! módulo o guarda em memória e só o refaz quando o DJ pede ou ao começar um lote: a cada
//! decisão o painel mostra as contagens novas, mas o acerto e os palpites só mudam no fim do lote.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use djpro_analysis::{
    genre::{Guess, MIN_PER_GENRE, Model},
    timbre::{self, TIMBRE_VERSION},
};
use djpro_core::{
    history::Origin,
    ids::{GenreId, TrackId},
};
use djpro_db::{
    genre_state::{self, GenreTally},
    query::{self, TrackRow},
    timbre::Candidate,
};
use rayon::prelude::*;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::{
    error::{IpcError, IpcResult},
    genre::{SWAP_MIN_CONFIDENCE, rejected_set, training_set},
    library::{ChangeResult, change_result},
    state::{AppState, guard},
};

/// Quantas faixas vêm num lote de treino.
const BATCH: usize = 20;
/// Confiança mínima para a revisão marcar uma faixa como "parece de outro gênero".
const DIVERGE: f32 = SWAP_MIN_CONFIDENCE;
/// Faixas testadas por gênero ao medir o acerto de cada um.
const BY_GENRE_SAMPLE: usize = 150;
/// Menos testadas que isso e o acerto de um gênero não é confiável o bastante para mostrar.
const MIN_CHECKED: u32 = 5;
/// Faixas por grupo de divergência na revisão (o resto vem pela contagem).
const MEMBERS: usize = 300;

/// O modelo treinado e o que se mediu dele. Fica em [`AppState`] até o próximo treino.
#[derive(Debug)]
pub(crate) struct Trained {
    model: Option<Model>,
    /// Nomes dos gêneros, na ordem usada pelo modelo.
    names: Vec<String>,
    accuracy: f32,
    learned: usize,
    /// Pares de gêneros que o modelo troca entre si (índices em `names`, nº de faixas).
    confusions: Vec<(usize, usize, u32)>,
    /// Acerto por gênero (índice de `names`): (faixas testadas, acertos).
    by_genre: Vec<(u32, u32)>,
}

/// Faixas e timbres lidos do banco.
struct Loaded {
    stored: Vec<Candidate>,
    vectors: Vec<Vec<f32>>,
}

fn load(c: &rusqlite::Connection) -> Result<Loaded, djpro_db::Error> {
    let stored = djpro_db::timbre::candidates(c, TIMBRE_VERSION)?;
    let vectors = stored.iter().map(|s| timbre::decode(&s.vector)).collect();
    Ok(Loaded { stored, vectors })
}

fn fit(l: &Loaded) -> Trained {
    let (names, labeled) = training_set(&l.stored, &l.vectors);
    let library: Vec<&[f32]> = l.vectors.iter().map(Vec::as_slice).collect();
    let model = Model::fit(&labeled, &library);
    Trained {
        accuracy: model.as_ref().map_or(0.0, |m| m.self_check(300)),
        learned: model.as_ref().map_or(labeled.len(), Model::size),
        confusions: model.as_ref().map_or_else(Vec::new, |m| m.confusions(300)),
        by_genre: model
            .as_ref()
            .map_or_else(Vec::new, |m| m.accuracy_by_genre(BY_GENRE_SAMPLE)),
        model,
        names,
    }
}

/// Treina de novo e guarda o resultado.
fn refit(state: &AppState, l: &Loaded) -> Arc<Trained> {
    let t = Arc::new(fit(l));
    *guard(&state.genre_model) = Some(Arc::clone(&t));
    t
}

/// O modelo guardado, ou um novo se ainda não houve treino nesta sessão.
fn current(state: &AppState, l: &Loaded) -> Arc<Trained> {
    let cached = guard(&state.genre_model).clone();
    cached.unwrap_or_else(|| refit(state, l))
}

/// Palpite já sem os gêneros que o DJ recusou para a faixa.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct GuessDto {
    pub(crate) genre: String,
    pub(crate) confidence: f32,
    pub(crate) alternatives: Vec<(String, f32)>,
}

/// O modelo guardado; se ainda não houve treino nesta sessão, treina agora com o que há no banco.
pub(crate) fn cached_or_fit(
    state: &AppState,
    c: &rusqlite::Connection,
) -> Result<Arc<Trained>, djpro_db::Error> {
    if let Some(t) = guard(&state.genre_model).clone() {
        return Ok(t);
    }
    Ok(refit(state, &load(c)?))
}

/// O palpite do modelo para uma faixa (já sem os gêneros que o DJ recusou para ela).
pub(crate) fn guess_for(
    t: &Trained,
    vector: &[f32],
    bpm: Option<f64>,
    rejected: &HashSet<(i64, String)>,
    track: i64,
) -> Option<GuessDto> {
    let g = t.model.as_ref()?.guess(vector, bpm)?;
    visible(t, &g, rejected, track)
}

fn visible(
    t: &Trained,
    g: &Guess,
    rejected: &HashSet<(i64, String)>,
    track: i64,
) -> Option<GuessDto> {
    let mut options = std::iter::once((g.genre, g.confidence))
        .chain(g.alternatives.iter().copied())
        .filter(|(gi, _)| !rejected.contains(&(track, t.names[*gi].to_lowercase())));
    let (best, confidence) = options.next()?;
    Some(GuessDto {
        genre: t.names[best].clone(),
        confidence,
        alternatives: options.map(|(gi, c)| (t.names[gi].clone(), c)).collect(),
    })
}

/// O palpite diverge do gênero atual com folga?
pub(crate) fn diverges(current: Option<&str>, g: &GuessDto) -> bool {
    current.is_some_and(|c| c.to_lowercase() != g.genre.to_lowercase()) && g.confidence >= DIVERGE
}

// ---- Painel do modelo ----

#[derive(Debug, Serialize)]
pub(crate) struct ModelGenre {
    id: i64,
    name: String,
    color: String,
    confirmed: i64,
    doubtful: i64,
    /// Já tem confirmadas o bastante para ser sugerido.
    suggestable: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct Confusion {
    a: String,
    b: String,
    tracks: u32,
}

#[derive(Debug, Serialize)]
pub(crate) struct ModelStatus {
    /// O modelo está treinado e pode palpitar (2 gêneros com o mínimo de confirmadas).
    ready: bool,
    /// Acerto estimado só sobre faixas confirmadas (0 a 1); muda a cada treino do modelo.
    accuracy: f32,
    /// Faixas confirmadas que entraram no treino.
    learned: usize,
    min_per_genre: usize,
    /// Gêneros com faixas, com as confirmadas **agora** (as contagens não esperam o treino).
    genres: Vec<ModelGenre>,
    confusions: Vec<Confusion>,
    confirmed: i64,
    unconfirmed: i64,
}

fn status_of(
    c: &rusqlite::Connection,
    t: Option<&Trained>,
) -> Result<ModelStatus, djpro_db::Error> {
    let tally = genre_state::tally(c)?;
    let confirmed = tally.iter().map(|g| g.confirmed).sum();
    let unconfirmed = tally.iter().map(|g| g.total - g.confirmed).sum();
    let min = i64::try_from(MIN_PER_GENRE).unwrap_or(3);
    Ok(ModelStatus {
        ready: t.is_some_and(|t| t.model.is_some()),
        accuracy: t.map_or(0.0, |t| t.accuracy),
        learned: t.map_or(0, |t| t.learned),
        min_per_genre: MIN_PER_GENRE,
        confusions: t.map_or_else(Vec::new, |t| {
            t.confusions
                .iter()
                .take(3)
                .map(|&(a, b, tracks)| Confusion {
                    a: t.names[a].clone(),
                    b: t.names[b].clone(),
                    tracks,
                })
                .collect()
        }),
        genres: tally
            .into_iter()
            .filter(|g| g.confirmed > 0 || g.total > 0)
            .map(|g| ModelGenre {
                suggestable: g.confirmed >= min,
                id: g.id,
                name: g.name,
                color: g.color,
                confirmed: g.confirmed,
                doubtful: g.doubtful,
            })
            .collect(),
        confirmed,
        unconfirmed,
    })
}

/// Painel do modelo: contagens de agora, acerto do último treino (sem refazer o modelo).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn genre_model_status(state: State<'_, AppState>) -> IpcResult<ModelStatus> {
    let cached = guard(&state.genre_model).clone();
    state.with_db(|c| status_of(c, cached.as_deref()))
}

/// Treina o modelo de novo com o que o DJ já confirmou ("Atualizar modelo", fim do lote).
#[tauri::command]
pub(crate) async fn genre_model_refresh(app: AppHandle) -> IpcResult<ModelStatus> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with_db(|c| {
            let t = refit(&state, &load(c)?);
            status_of(c, Some(&t))
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

// ---- Treinar: fila e cartão ----

/// Por que o app escolheu esta faixa para o DJ ensinar.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Why {
    /// O gênero do arquivo ainda não tem exemplos confirmados o bastante.
    Seed,
    /// O gênero do arquivo discorda do palpite com confiança alta.
    Disagree,
    /// Os votos do modelo estão divididos.
    Uncertain,
}

#[derive(Debug, Serialize)]
pub(crate) struct TrainItem {
    row: TrackRow,
    why: Why,
    guess: Option<GuessDto>,
}

/// Escolhe o próximo lote de faixas para ensinar e treina o modelo com o que já foi confirmado.
/// `exclude`: faixas já vistas neste lote (puladas); `focus`: dois gêneros que o modelo confunde.
#[tauri::command]
pub(crate) async fn genre_train_queue(
    app: AppHandle,
    exclude: Vec<i64>,
    focus: Option<(String, String)>,
) -> IpcResult<Vec<TrainItem>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with_db(|c| {
            let l = load(c)?;
            let t = refit(&state, &l);
            let rejected = rejected_set(c)?;
            let skip: HashSet<i64> = exclude.into_iter().collect();
            let picks = pick(&t, &l, &rejected, &skip, focus.as_ref());
            let ids: Vec<TrackId> = picks.iter().map(|p| l.stored[p.0].id).collect();
            let mut rows: HashMap<i64, TrackRow> = query::tracks_by_ids(c, &ids)?
                .into_iter()
                .map(|r| (r.id.0, r))
                .collect();
            Ok(picks
                .into_iter()
                .filter_map(|(i, why, guess)| {
                    Some(TrainItem {
                        row: rows.remove(&l.stored[i].id.0)?,
                        why,
                        guess,
                    })
                })
                .collect())
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

/// (índice em `stored`, motivo, palpite) das faixas do lote, na ordem de apresentação.
fn pick(
    t: &Trained,
    l: &Loaded,
    rejected: &HashSet<(i64, String)>,
    skip: &HashSet<i64>,
    focus: Option<&(String, String)>,
) -> Vec<(usize, Why, Option<GuessDto>)> {
    let min = i64::try_from(MIN_PER_GENRE).unwrap_or(3);
    let mut confirmed_per: HashMap<String, i64> = HashMap::new();
    for s in l.stored.iter().filter(|s| s.genre_state.trains()) {
        if let Some(g) = &s.genre {
            *confirmed_per.entry(g.to_lowercase()).or_default() += 1;
        }
    }
    let lacks = |g: &str| confirmed_per.get(&g.to_lowercase()).copied().unwrap_or(0) < min;
    let in_focus = |name: Option<&str>| {
        focus.is_none_or(|(a, b)| {
            name.is_some_and(|n| n.eq_ignore_ascii_case(a) || n.eq_ignore_ascii_case(b))
        })
    };
    let candidates: Vec<usize> = (0..l.stored.len())
        .filter(|&i| {
            let s = &l.stored[i];
            !s.genre_state.trains() && !l.vectors[i].is_empty() && !skip.contains(&s.id.0)
        })
        .collect();

    let mut scored: Vec<(f32, usize, Why, Option<GuessDto>)> = match &t.model {
        Some(model) => candidates
            .par_iter()
            .filter_map(|&i| {
                let s = &l.stored[i];
                let guess = model
                    .guess(&l.vectors[i], s.bpm)
                    .and_then(|g| visible(t, &g, rejected, s.id.0));
                let focused = in_focus(s.genre.as_deref())
                    || guess.as_ref().is_some_and(|g| in_focus(Some(&g.genre)));
                if !focused {
                    return None;
                }
                if let Some(g) = &guess
                    && diverges(s.genre.as_deref(), g)
                {
                    return Some((2.0 + g.confidence, i, Why::Disagree, guess));
                }
                if s.genre.as_deref().is_some_and(lacks) {
                    return Some((1.5, i, Why::Seed, guess));
                }
                let g = guess.as_ref()?;
                let second = g.alternatives.first().map_or(0.0, |a| a.1);
                let score = 1.0 - (g.confidence - second);
                (second > 0.0).then_some((score, i, Why::Uncertain, guess))
            })
            .collect(),
        // Sem modelo: o DJ ainda não ensinou o bastante. Pede exemplos dos gêneros do arquivo
        // que mais faltam, começando pelos que parecem mais típicos (perto da média do gênero).
        None => seeds(l, &candidates, &lacks),
    };
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));

    // Varia os gêneros: nenhum passa de metade do lote.
    let cap = (BATCH / 2).max(3);
    let mut per_genre: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    for (_, i, why, guess) in scored {
        let key = l.stored[i].genre.clone().unwrap_or_default().to_lowercase();
        let n = per_genre.entry(key).or_default();
        if *n >= cap {
            continue;
        }
        *n += 1;
        out.push((i, why, guess));
        if out.len() >= BATCH {
            break;
        }
    }
    out
}

/// Sementes quando não há modelo: por gênero do arquivo sem exemplos confirmados, as faixas mais
/// próximas da média do gênero. A pontuação alterna os gêneros (a 1ª de cada vem antes das 2ªs).
fn seeds(
    l: &Loaded,
    candidates: &[usize],
    lacks: &dyn Fn(&str) -> bool,
) -> Vec<(f32, usize, Why, Option<GuessDto>)> {
    let mut by_genre: HashMap<String, Vec<usize>> = HashMap::new();
    for &i in candidates {
        if let Some(g) = l.stored[i].genre.as_deref().filter(|g| lacks(g)) {
            by_genre.entry(g.to_lowercase()).or_default().push(i);
        }
    }
    let mut out = Vec::new();
    for members in by_genre.values() {
        let dims = l.vectors[members[0]].len();
        let same: Vec<usize> = members
            .iter()
            .copied()
            .filter(|&i| l.vectors[i].len() == dims)
            .collect();
        #[allow(clippy::cast_precision_loss)]
        let mean: Vec<f32> = (0..dims)
            .map(|d| same.iter().map(|&i| l.vectors[i][d]).sum::<f32>() / same.len().max(1) as f32)
            .collect();
        let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        let mut ranked: Vec<(f32, usize)> = same
            .iter()
            .map(|&i| {
                let dot: f32 = l.vectors[i].iter().zip(&mean).map(|(a, b)| a * b).sum();
                (dot / (norm(&l.vectors[i]) * norm(&mean)), i)
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (rank, (_, i)) in ranked.into_iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            out.push((1.5 - rank as f32 * 0.01, i, Why::Seed, None));
        }
    }
    out
}

#[derive(Debug, Serialize)]
pub(crate) struct Neighbor {
    id: i64,
    title: Option<String>,
    artist: Option<String>,
    genre: Option<String>,
    genre_color: Option<String>,
    /// 0 a 1.
    similarity: f32,
}

#[derive(Debug, Serialize)]
pub(crate) struct TrainCard {
    guess: Option<GuessDto>,
    /// As confirmadas mais parecidas: o "por quê" do palpite.
    neighbors: Vec<Neighbor>,
}

/// Palpite e vizinhas da faixa, com o modelo do último treino.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn genre_train_card(state: State<'_, AppState>, id: TrackId) -> IpcResult<TrainCard> {
    let trained = guard(&state.genre_model).clone();
    state.with_db(|c| {
        let empty = TrainCard {
            guess: None,
            neighbors: Vec::new(),
        };
        let (Some(t), Some(bytes)) = (
            trained.as_deref(),
            djpro_db::timbre::vector_of(c, id, TIMBRE_VERSION)?,
        ) else {
            return Ok(empty);
        };
        let Some(model) = &t.model else {
            return Ok(empty);
        };
        let Some(row) = query::tracks_by_ids(c, &[id])?.into_iter().next() else {
            return Ok(empty);
        };
        let vector = timbre::decode(&bytes);
        let rejected = rejected_set(c)?;
        let guess = model
            .guess(&vector, row.bpm)
            .and_then(|g| visible(t, &g, &rejected, id.0));
        let near = model.neighbors(&vector, row.bpm, 3);
        let ids: Vec<TrackId> = near.iter().map(|n| TrackId(n.0)).collect();
        let rows: HashMap<i64, TrackRow> = query::tracks_by_ids(c, &ids)?
            .into_iter()
            .map(|r| (r.id.0, r))
            .collect();
        let neighbors = near
            .into_iter()
            .filter_map(|(tag, _, similarity)| {
                let r = rows.get(&tag)?;
                Some(Neighbor {
                    id: tag,
                    title: r.title.clone(),
                    artist: r.artist.clone(),
                    genre: r.genre.clone(),
                    genre_color: r.genre_color.clone(),
                    similarity,
                })
            })
            .collect();
        Ok(TrainCard { guess, neighbors })
    })
}

/// "Tirar esta faixa do treino": o gênero dela deixa de ser confirmado, sem mudar de gênero.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // o Tauri entrega os argumentos por valor
pub(crate) fn genre_untrain(
    state: State<'_, AppState>,
    ids: Vec<TrackId>,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = genre_state::untrain(c, &ids, &Origin::User, Some("treinar"), now())?;
        change_result(c, a)
    })
}

/// "Esquecer o treino deste gênero": as faixas confirmadas nele voltam a "do arquivo".
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn genre_forget(state: State<'_, AppState>, genre: i64) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = genre_state::forget(c, GenreId(genre), &Origin::User, Some("treinar"), now())?;
        change_result(c, a)
    })
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

// ---- Revisar ----

#[derive(Debug, Serialize)]
pub(crate) struct ReviewGroup {
    #[serde(flatten)]
    tally: GenreTally,
    /// Com gênero ainda não confirmado (do arquivo, sem revisão ou duvidoso).
    unconfirmed: i64,
    /// Dessas, quantas o modelo acha que são de outro gênero, com folga.
    divergent: i64,
    /// Acerto do modelo neste gênero (0 a 1), medido nas faixas confirmadas dele; `None` se há
    /// poucas confirmadas para medir.
    accuracy: Option<f32>,
    /// Quantas confirmadas entraram na medida.
    checked: u32,
}

#[derive(Debug, Serialize)]
pub(crate) struct ReviewOverview {
    /// Há modelo para apontar divergências.
    model_ready: bool,
    confirmed: i64,
    unconfirmed: i64,
    divergent: i64,
    /// Gêneros com faixas por confirmar: favoritos primeiro, depois os com mais divergências.
    groups: Vec<ReviewGroup>,
}

/// Faixas por confirmar com o palpite que diverge do gênero atual: (índice, palpite).
fn divergences(
    t: &Trained,
    l: &Loaded,
    rejected: &HashSet<(i64, String)>,
) -> Vec<(usize, GuessDto)> {
    let Some(model) = &t.model else {
        return Vec::new();
    };
    (0..l.stored.len())
        .into_par_iter()
        .filter_map(|i| {
            let s = &l.stored[i];
            if s.genre_state.trains() || s.genre.is_none() || l.vectors[i].is_empty() {
                return None;
            }
            let g = model
                .guess(&l.vectors[i], s.bpm)
                .and_then(|g| visible(t, &g, rejected, s.id.0))?;
            diverges(s.genre.as_deref(), &g).then_some((i, g))
        })
        .collect()
}

/// Visão geral da revisão: um grupo por gênero que ainda tem faixas por confirmar.
#[tauri::command]
pub(crate) async fn genre_review(app: AppHandle) -> IpcResult<ReviewOverview> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with_db(|c| {
            let l = load(c)?;
            let t = current(&state, &l);
            let rejected = rejected_set(c)?;
            let mut per_genre: HashMap<String, i64> = HashMap::new();
            for (i, _) in divergences(&t, &l, &rejected) {
                if let Some(g) = &l.stored[i].genre {
                    *per_genre.entry(g.to_lowercase()).or_default() += 1;
                }
            }
            let tally = genre_state::tally(c)?;
            let confirmed = tally.iter().map(|g| g.confirmed).sum();
            let mut groups: Vec<ReviewGroup> = tally
                .into_iter()
                .filter(|g| g.total > g.confirmed)
                .map(|g| {
                    let (checked, hits) = t
                        .names
                        .iter()
                        .position(|n| n.to_lowercase() == g.name.to_lowercase())
                        .and_then(|i| t.by_genre.get(i).copied())
                        .unwrap_or((0, 0));
                    ReviewGroup {
                        unconfirmed: g.total - g.confirmed,
                        divergent: per_genre.get(&g.name.to_lowercase()).copied().unwrap_or(0),
                        #[allow(clippy::cast_precision_loss)]
                        accuracy: (checked >= MIN_CHECKED).then(|| hits as f32 / checked as f32),
                        checked,
                        tally: g,
                    }
                })
                .collect();
            // Os favoritos vêm primeiro: são os que o DJ mede; dentro de cada bloco, os com mais
            // divergências.
            groups.sort_by(|a, b| {
                b.tally
                    .favorite
                    .cmp(&a.tally.favorite)
                    .then(b.divergent.cmp(&a.divergent))
                    .then(b.unconfirmed.cmp(&a.unconfirmed))
                    .then(
                        a.tally
                            .name
                            .to_lowercase()
                            .cmp(&b.tally.name.to_lowercase()),
                    )
            });
            Ok(ReviewOverview {
                model_ready: t.model.is_some(),
                confirmed,
                unconfirmed: groups.iter().map(|g| g.unconfirmed).sum(),
                divergent: groups.iter().map(|g| g.divergent).sum(),
                groups,
            })
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

#[derive(Debug, Serialize)]
pub(crate) struct Member {
    id: i64,
    title: Option<String>,
    artist: Option<String>,
    bpm: Option<f64>,
    confidence: f32,
}

/// "Parecem Funk": as faixas do grupo que o modelo acha de outro gênero.
#[derive(Debug, Serialize)]
pub(crate) struct Cluster {
    genre: String,
    color: Option<String>,
    count: usize,
    avg_confidence: f32,
    /// Até 300, as mais confiantes primeiro.
    members: Vec<Member>,
}

#[derive(Debug, Serialize)]
pub(crate) struct GroupDetail {
    model_ready: bool,
    clusters: Vec<Cluster>,
    /// Sem divergência forte e com o áudio analisado: "confirmar estas".
    agree: Vec<i64>,
    /// Sem o áudio analisado: o app não tem como opinar.
    unanalyzed: usize,
    /// Todas as por confirmar do grupo ("Está tudo certo").
    all: Vec<i64>,
}

/// Detalhe de um gênero: divergências por gênero sugerido e as que não divergem.
#[tauri::command]
pub(crate) async fn genre_review_group(app: AppHandle, genre: i64) -> IpcResult<GroupDetail> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with_db(|c| {
            let l = load(c)?;
            let t = current(&state, &l);
            let rejected = rejected_set(c)?;
            let tally = genre_state::tally(c)?;
            let Some(this) = tally.iter().find(|g| g.id == genre) else {
                return Ok(GroupDetail {
                    model_ready: t.model.is_some(),
                    clusters: Vec::new(),
                    agree: Vec::new(),
                    unanalyzed: 0,
                    all: Vec::new(),
                });
            };
            let name = this.name.to_lowercase();
            let in_group = |i: usize| {
                let s = &l.stored[i];
                !s.genre_state.trains()
                    && s.genre.as_deref().is_some_and(|g| g.to_lowercase() == name)
            };
            let div: HashMap<usize, GuessDto> = divergences(&t, &l, &rejected)
                .into_iter()
                .filter(|(i, _)| in_group(*i))
                .collect();
            let (mut all, mut agree, mut unanalyzed) = (Vec::new(), Vec::new(), 0);
            for i in (0..l.stored.len()).filter(|&i| in_group(i)) {
                all.push(l.stored[i].id.0);
                if l.vectors[i].is_empty() {
                    unanalyzed += 1;
                } else if !div.contains_key(&i) {
                    agree.push(l.stored[i].id.0);
                }
            }
            let ids: Vec<TrackId> = div.keys().map(|&i| l.stored[i].id).collect();
            let rows: HashMap<i64, TrackRow> = query::tracks_by_ids(c, &ids)?
                .into_iter()
                .map(|r| (r.id.0, r))
                .collect();
            let colors: HashMap<String, String> = tally
                .iter()
                .map(|g| (g.name.to_lowercase(), g.color.clone()))
                .collect();
            let mut by_target: HashMap<String, Vec<(i64, f32)>> = HashMap::new();
            for (i, g) in &div {
                by_target
                    .entry(g.genre.clone())
                    .or_default()
                    .push((l.stored[*i].id.0, g.confidence));
            }
            let mut clusters: Vec<Cluster> = by_target
                .into_iter()
                .map(|(genre, mut list)| {
                    list.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                    #[allow(clippy::cast_precision_loss)]
                    let avg = list.iter().map(|m| m.1).sum::<f32>() / list.len() as f32;
                    Cluster {
                        color: colors.get(&genre.to_lowercase()).cloned(),
                        count: list.len(),
                        avg_confidence: avg,
                        members: list
                            .into_iter()
                            .take(MEMBERS)
                            .filter_map(|(id, confidence)| {
                                let r = rows.get(&id)?;
                                Some(Member {
                                    id,
                                    title: r.title.clone(),
                                    artist: r.artist.clone(),
                                    bpm: r.bpm,
                                    confidence,
                                })
                            })
                            .collect(),
                        genre,
                    }
                })
                .collect();
            clusters.sort_by(|a, b| b.count.cmp(&a.count).then(a.genre.cmp(&b.genre)));
            Ok(GroupDetail {
                model_ready: t.model.is_some(),
                clusters,
                agree,
                unanalyzed,
                all,
            })
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_precision_loss)]
mod tests {
    use djpro_db::genre_state::GenreState;

    use super::*;

    /// Faixa com timbre num de dois "grupos" (a coordenada alta), para o modelo separar.
    fn cand(id: i64, genre: &str, state: GenreState, group: usize) -> Candidate {
        let mut v = [0.0_f32; 4];
        v[group] = 1.0 + (id % 5) as f32 * 0.02;
        v[3] = 0.1 * (id % 3) as f32;
        Candidate {
            id: TrackId(id),
            vector: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
            bpm: Some(120.0 + group as f64 * 10.0),
            key: None,
            genre: Some(genre.into()),
            genre_state: state,
        }
    }

    fn loaded(stored: Vec<Candidate>) -> Loaded {
        let vectors = stored.iter().map(|s| timbre::decode(&s.vector)).collect();
        Loaded { stored, vectors }
    }

    fn library() -> Loaded {
        let mut v = Vec::new();
        // 20 confirmadas de cada gênero ensinam o modelo (os 15 vizinhos que votam ficam no gênero).
        for i in 0..20 {
            v.push(cand(i, "Funk", GenreState::Confirmed, 0));
            v.push(cand(100 + i, "House", GenreState::Confirmed, 1));
        }
        // Do arquivo: uma "Eletrônica" que soa a Funk (diverge) e uma que soa a House.
        v.push(cand(200, "Eletrônica", GenreState::File, 0));
        v.push(cand(201, "Eletrônica", GenreState::File, 1));
        // Um "House" do arquivo que soa a House (concorda).
        v.push(cand(202, "House", GenreState::File, 1));
        loaded(v)
    }

    #[test]
    fn queue_asks_for_tracks_that_disagree_and_never_for_confirmed_ones() {
        let l = library();
        let t = fit(&l);
        assert!(t.model.is_some());
        let picks = pick(&t, &l, &HashSet::new(), &HashSet::new(), None);
        let ids: Vec<i64> = picks.iter().map(|p| l.stored[p.0].id.0).collect();
        assert!(
            ids.iter().all(|&id| id >= 200),
            "confirmadas não voltam: {ids:?}"
        );
        let funk_like = picks.iter().find(|p| l.stored[p.0].id.0 == 200).unwrap();
        assert_eq!(funk_like.1, Why::Disagree);
        assert_eq!(funk_like.2.as_ref().unwrap().genre, "Funk");
        // As já puladas ficam de fora.
        let skip: HashSet<i64> = [200].into();
        let again = pick(&t, &l, &HashSet::new(), &skip, None);
        assert!(again.iter().all(|p| l.stored[p.0].id.0 != 200));
    }

    #[test]
    fn rejected_genres_are_not_guessed_back() {
        let l = library();
        let t = fit(&l);
        let rejected: HashSet<(i64, String)> = [(200, "funk".to_owned())].into();
        let div = divergences(&t, &l, &rejected);
        assert!(div.iter().all(|(i, _)| l.stored[*i].id.0 != 200), "{div:?}");
    }

    #[test]
    fn without_a_model_the_queue_seeds_the_genres_that_lack_examples() {
        // Nada confirmado: o modelo não existe e a fila pede exemplos dos gêneros do arquivo.
        let l = loaded(
            (0..4)
                .map(|i| cand(i, "Funk", GenreState::File, 0))
                .chain((10..14).map(|i| cand(i, "House", GenreState::File, 1)))
                .collect(),
        );
        let t = fit(&l);
        assert!(t.model.is_none());
        let picks = pick(&t, &l, &HashSet::new(), &HashSet::new(), None);
        assert_eq!(picks.len(), 8);
        assert!(picks.iter().all(|p| p.1 == Why::Seed && p.2.is_none()));
    }

    #[test]
    fn focus_keeps_only_the_confused_pair() {
        let l = library();
        let t = fit(&l);
        let focus = ("House".to_owned(), "House".to_owned());
        let picks = pick(&t, &l, &HashSet::new(), &HashSet::new(), Some(&focus));
        assert!(!picks.is_empty());
        assert!(picks.iter().all(|p| {
            let s = &l.stored[p.0];
            s.genre.as_deref() == Some("House") || p.2.as_ref().is_some_and(|g| g.genre == "House")
        }));
    }
}
