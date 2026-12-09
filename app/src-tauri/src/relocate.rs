//! Tela "Reconectar pastas" (spec §5.3, §7.8): trocar a raiz de uma pasta que mudou de lugar
//! (outro computador, outra letra de unidade) e procurar faixas ausentes em outras pastas.
//! O trabalho fica no núcleo (`djpro_scan::relocate` + `djpro_db::relocate`); aqui só se expõe
//! à UI. Cada religação é uma ação do histórico (dá para desfazer).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use djpro_core::{history::Origin, ids::TrackId, jobs::CancelToken};
use djpro_db::{
    query::{self, TrackRow},
    relocate::{self, Skipped},
};
use djpro_scan::relocate::{MatchLevel, locate, revalidate};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::{
    error::{IpcError, IpcResult},
    library::{ChangeResult, change_result},
    state::{AppState, guard},
};

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Uma pasta da área de trabalho e se ela existe neste computador.
#[derive(Debug, Serialize)]
pub(crate) struct SourceStatus {
    id: i64,
    root: String,
    reachable: bool,
    tracks: i64,
    missing: i64,
}

/// As pastas da área de trabalho, com quantas faixas faltam.
#[tauri::command]
pub(crate) fn relocate_sources(state: State<'_, AppState>) -> IpcResult<Vec<SourceStatus>> {
    let list = state.with_db(|c| relocate::source_overview(c))?;
    Ok(list
        .into_iter()
        .map(|s| SourceStatus {
            reachable: Path::new(&s.root).is_dir(),
            id: s.id,
            root: s.root,
            tracks: s.tracks,
            missing: s.missing,
        })
        .collect())
}

/// Caminho absoluto com `/`, como as raízes são guardadas.
fn root_of(path: &str) -> IpcResult<(PathBuf, String)> {
    let abs = std::path::absolute(path).map_err(|e| IpcError {
        code: "io",
        detail: e.to_string(),
    })?;
    if !abs.is_dir() {
        return Err(IpcError::not_found(path));
    }
    let text = abs.to_string_lossy().replace('\\', "/");
    Ok((abs, text))
}

/// O que acontece com as faixas da pasta se ela passar a apontar para `new_root`.
#[derive(Debug, Serialize)]
pub(crate) struct RemapPreview {
    /// Arquivos que estão lá e são os mesmos.
    found: usize,
    /// Não estão lá (ficam ausentes).
    missing: usize,
    /// Estão lá, mas mudaram (ficam "para revisar").
    mismatched: usize,
}

/// Prévia da troca de raiz, sem alterar nada.
#[tauri::command]
pub(crate) async fn relocate_remap_preview(
    app: AppHandle,
    source: i64,
    new_root: String,
) -> IpcResult<RemapPreview> {
    tauri::async_runtime::spawn_blocking(move || {
        let (abs, _) = root_of(&new_root)?;
        let state = app.state::<AppState>();
        let (_, rep) = state.with_db(|c| {
            revalidate(c, source, &abs).map_err(|e| djpro_db::Error::Invalid {
                field: "root_path",
                value: e.to_string(),
            })
        })?;
        Ok(RemapPreview {
            found: rep.found,
            missing: rep.missing,
            mismatched: rep.mismatched,
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

/// Troca a raiz da pasta (uma ação no histórico).
#[tauri::command]
pub(crate) async fn relocate_remap_apply(
    app: AppHandle,
    source: i64,
    new_root: String,
) -> IpcResult<ChangeResult> {
    tauri::async_runtime::spawn_blocking(move || {
        let (abs, text) = root_of(&new_root)?;
        let state = app.state::<AppState>();
        state.with_db(|c| {
            let (reval, _) = revalidate(c, source, &abs).map_err(|e| djpro_db::Error::Invalid {
                field: "root_path",
                value: e.to_string(),
            })?;
            let a = relocate::remap_root(c, source, &text, &reval, &Origin::User, now())?;
            change_result(c, Some(a))
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

/// Um arquivo que parece ser uma faixa ausente.
#[derive(Debug, Serialize)]
pub(crate) struct Candidate {
    row: TrackRow,
    path: String,
    /// `rel-path`, `name-size`, `quick-hash` ou `file-hash`.
    level: &'static str,
    confidence: f32,
    ambiguous: bool,
    /// Reconhecido pelo conteúdo e sem concorrente: pode religar sem perguntar.
    exact: bool,
    /// O arquivo está dentro de uma pasta da biblioteca (só esses podem ser religados).
    inside: bool,
}

const fn level_key(l: MatchLevel) -> &'static str {
    match l {
        MatchLevel::RelPath => "rel-path",
        MatchLevel::NameSize => "name-size",
        MatchLevel::QuickHash => "quick-hash",
        MatchLevel::FileHash => "file-hash",
    }
}

/// Procura as faixas ausentes nas pastas `roots`. Pode demorar (varre as pastas): roda fora da
/// thread da UI e pode ser cancelada com [`relocate_cancel`].
#[tauri::command]
pub(crate) async fn relocate_search(
    app: AppHandle,
    roots: Vec<String>,
) -> IpcResult<Vec<Candidate>> {
    let cancel = {
        let state = app.state::<AppState>();
        let mut running = guard(&state.relocate);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    let result = tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        move || -> IpcResult<Vec<Candidate>> {
            let roots: Vec<PathBuf> = roots
                .iter()
                .map(|r| std::path::absolute(r).unwrap_or_else(|_| PathBuf::from(r)))
                .collect();
            let state = app.state::<AppState>();
            // A busca abre a própria conexão: varrer as pastas não pode travar a tela.
            let ws = crate::commands::lock(&state)
                .clone()
                .ok_or_else(IpcError::no_workspace)?;
            let conn = djpro_db::open(&ws.cache_dir())?;
            let found = locate(&conn, None, &roots, &cancel)?;
            let ids: Vec<TrackId> = found.iter().map(|f| f.track).collect();
            let rows = query::tracks_by_ids(&conn, &ids)?;
            Ok(found
                .into_iter()
                .filter_map(|f| {
                    let row = rows.iter().find(|r| r.id == f.track)?.clone();
                    let inside = relocate::source_of(&conn, &f.path).ok().flatten().is_some();
                    Some(Candidate {
                        inside,
                        row,
                        path: f.path.to_string_lossy().into_owned(),
                        level: level_key(f.level),
                        confidence: f.confidence,
                        ambiguous: f.ambiguous,
                        exact: inside && f.is_exact(),
                    })
                })
                .collect())
        }
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()));
    *guard(&app.state::<AppState>().relocate) = None;
    result?
}

#[tauri::command]
pub(crate) fn relocate_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.relocate).as_ref() {
        t.cancel();
    }
}

/// Dispensa (ou volta a cobrar) faixas ausentes da lista "Ausentes". Não apaga nada: a faixa
/// continua no banco e some só dessa lista; desfaz com Ctrl+Z.
#[tauri::command]
pub(crate) fn missing_dismiss(
    state: State<'_, AppState>,
    ids: Vec<TrackId>,
    dismissed: bool,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let action = relocate::set_dismissed(c, &ids, dismissed, &Origin::User, now())?;
        change_result(c, action)
    })
}

/// Faixa que não foi religada e o porquê (`outside-sources`, `occupied`, `not-missing`).
#[derive(Debug, Serialize)]
pub(crate) struct SkippedDto {
    track: TrackId,
    reason: &'static str,
}

#[derive(Debug, Serialize)]
pub(crate) struct RelinkResult {
    #[serde(flatten)]
    change: ChangeResult,
    skipped: Vec<SkippedDto>,
}

/// Religa as faixas aos arquivos escolhidos (uma ação no histórico).
#[tauri::command]
pub(crate) fn relocate_apply(
    state: State<'_, AppState>,
    matches: Vec<(TrackId, String)>,
) -> IpcResult<RelinkResult> {
    let matches: Vec<(TrackId, PathBuf)> = matches
        .into_iter()
        .map(|(id, p)| (id, PathBuf::from(p)))
        .collect();
    state.with_db(|c| {
        let (action, skipped) = relocate::relink(c, &matches, &Origin::User, now())?;
        Ok(RelinkResult {
            change: change_result(c, action)?,
            skipped: skipped
                .into_iter()
                .map(|(track, s)| SkippedDto {
                    track,
                    reason: match s {
                        Skipped::OutsideSources => "outside-sources",
                        Skipped::Occupied => "occupied",
                        Skipped::NotMissing => "not-missing",
                    },
                })
                .collect(),
        })
    })
}
