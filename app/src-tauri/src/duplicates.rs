//! Central de duplicatas (spec §7.5): listar, ignorar e resolver (cópias vão para a lixeira
//! do SO, com desfazer pela mesma pilha do Ctrl+Z).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use djpro_core::{history::Origin, ids::TrackId};
use djpro_db::{
    duplicates::{self, Group, Level},
    edit, query,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    library::{ChangeResult, change_result},
    state::AppState,
};

/// Comparação de fingerprints usada na detecção de "mesma música".
pub(crate) const SIMILAR: fn(&[u32], &[u32]) -> f32 = djpro_analysis::signature::coverage;

/// Identidade usada para reconferir um arquivo antes de movê-lo: o hash do arquivo nas
/// idênticas e o hash do áudio decodificado nas de mesmo áudio. Outros níveis são escolha do
/// usuário e não têm o que reconferir.
fn identity(level: Level, path: &Path) -> Option<Result<String, String>> {
    match level {
        Level::Identical => Some(djpro_scan::full_hash(path).map_err(|e| e.to_string())),
        Level::SameAudio => Some(
            djpro_audio::signature_of_file(path)
                .map(|s| s.audio_hash)
                .map_err(|e| e.to_string()),
        ),
        Level::SameSong | Level::Version => None,
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct DuplicatesDto {
    groups: Vec<Group>,
    files: usize,
    recoverable_bytes: i64,
    /// O que o "Aplicar todas" resolve sozinho: grupos de áudio igual (spec §7.5).
    auto: AutoSummary,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct AutoSummary {
    groups: usize,
    /// Cópias que iriam para a lixeira.
    files: usize,
    bytes: i64,
}

/// Marca como ausentes as faixas dos grupos cujo arquivo não existe mais (apagado ou movido à
/// mão), para que deixem de aparecer. Devolve quantas eram.
pub(crate) fn drop_missing(conn: &mut rusqlite::Connection, groups: &[Group]) -> IpcResult<usize> {
    let gone: Vec<TrackId> = groups
        .iter()
        .flat_map(|g| g.members.iter())
        .filter(|m| !m.path.exists())
        .map(|m| m.id)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if gone.is_empty() {
        return Ok(0);
    }
    let tx = conn.transaction().map_err(djpro_db::Error::from)?;
    let n = djpro_db::library::mark_missing(&tx, &gone, now())?;
    tx.commit().map_err(djpro_db::Error::from)?;
    Ok(n)
}

/// Procura duplicatas em todas as fontes. Confirma as idênticas lendo os arquivos inteiros
/// (só os candidatos), por isso roda fora da thread da interface.
#[tauri::command]
pub(crate) async fn duplicates_list(app: AppHandle) -> IpcResult<DuplicatesDto> {
    let ws = lock(&app.state::<AppState>())
        .clone()
        .ok_or_else(IpcError::no_workspace)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // Conexão própria: a leitura dos arquivos e a comparação das fingerprints podem levar
        // minutos num pendrive, e a conexão da interface não pode ficar presa esse tempo todo
        // (os comandos da janela esperam por ela na thread principal e a janela congela).
        let mut c = djpro_db::open(&ws.cache_dir())?;
        duplicates::ensure_file_hashes(&c, now(), &djpro_scan::full_hash)?;
        // Arquivo apagado ou movido à mão: sai da lista (a faixa vira "ausente") e a busca
        // refaz, já que um grupo pode ter ficado com um membro só.
        let mut missing = true;
        for _ in 0..2 {
            if !missing {
                break;
            }
            missing = duplicates::find_groups(&c, &SIMILAR)
                .map_err(IpcError::from)
                .and_then(|g| drop_missing(&mut c, &g))?
                > 0;
        }
        // Nada mudou desde a última busca: devolve o resultado guardado sem comparar tudo de novo.
        let key = format!(
            "{}|{}",
            ws.cache_dir().display(),
            duplicates::state_key(&c)?
        );
        if let Some((k, dto)) = state
            .dup_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            && *k == key
        {
            return Ok(dto.clone());
        }
        let (groups, auto) = duplicates::find_groups_and_auto(&c, &SIMILAR)?;
        let dto = DuplicatesDto {
            auto: AutoSummary {
                groups: auto.len(),
                files: auto.iter().map(|g| g.members.len() - 1).sum(),
                bytes: auto.iter().map(|g| g.recoverable_bytes).sum(),
            },
            files: groups.iter().map(|g| g.members.len()).sum(),
            recoverable_bytes: groups.iter().map(|g| g.recoverable_bytes).sum(),
            groups,
        };
        *state
            .dup_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((key, dto.clone()));
        Ok(dto)
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

/// Deslocamento de cada faixa em relação à primeira, para o A/B tocar as versões alinhadas.
#[derive(Debug, Serialize)]
pub(crate) struct Alignment {
    id: TrackId,
    /// O instante `t` da primeira faixa corresponde a `t + offset_ms` nesta.
    offset_ms: i64,
    /// Achou o trecho em comum (sem fingerprint, fica 0 e `false`).
    aligned: bool,
}

/// Alinha as faixas de um grupo pela fingerprint (spec §7.5, "Comparar A/B").
#[tauri::command]
pub(crate) async fn duplicates_align(
    app: AppHandle,
    ids: Vec<TrackId>,
) -> IpcResult<Vec<Alignment>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let fps = state.with_db(|c| duplicates::fingerprints(c, &ids))?;
        let Some((_, reference)) = fps.first() else {
            return Ok(Vec::new());
        };
        Ok(fps
            .iter()
            .enumerate()
            .map(|(i, (id, fp))| {
                let off = if i == 0 {
                    Some(0)
                } else {
                    djpro_analysis::signature::offset_ms(reference, fp)
                };
                Alignment {
                    id: *id,
                    offset_ms: off.unwrap_or(0),
                    aligned: off.is_some(),
                }
            })
            .collect())
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

#[tauri::command]
pub(crate) fn duplicates_ignore(state: State<'_, AppState>, key: String) -> IpcResult<()> {
    state.with_db(|c| duplicates::ignore(c, &key, now()))
}

#[tauri::command]
pub(crate) fn duplicates_unignore(state: State<'_, AppState>, key: String) -> IpcResult<()> {
    state.with_db(|c| duplicates::unignore(c, &key))
}

#[derive(Debug, Serialize)]
pub(crate) struct ResolveReport {
    trashed: usize,
    failed: Vec<Failure>,
    can_undo: bool,
    can_redo: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Failure {
    id: i64,
    code: &'static str,
}

impl Failure {
    pub(crate) fn new(id: TrackId, code: &'static str) -> Self {
        Self { id: id.0, code }
    }
}

fn fail(id: TrackId, code: &'static str, e: &dyn std::fmt::Display) -> Failure {
    // Falha por arquivo (permissão, sumiu, corrompido): vai para a UI, não para o Sentry (RUST-G).
    tracing::info!(faixa = id.0, erro = %e, "não foi possível resolver");
    Failure { id: id.0, code }
}

/// Mantém `keep` e manda as outras cópias do grupo para a lixeira.
///
/// Nas idênticas, relê os arquivos antes: se algum mudou desde a listagem, não é mais cópia e
/// fica de fora (`changed`). Nada é apagado de vez: a lixeira do SO guarda os arquivos.
#[tauri::command]
pub(crate) async fn duplicates_resolve(
    app: AppHandle,
    key: String,
    keep: TrackId,
) -> IpcResult<ResolveReport> {
    let ws = lock(&app.state::<AppState>())
        .clone()
        .ok_or_else(IpcError::no_workspace)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // Conexão própria para a busca (ver `duplicates_list`); o cadeado da interface só é
        // tomado, por pouco tempo, para registrar o resultado.
        let mut own = djpro_db::open(&ws.cache_dir())?;
        let group = duplicates::find_groups(&own, &SIMILAR)?
            .into_iter()
            .find(|g| g.key == key)
            .ok_or_else(|| IpcError::not_found("grupo não encontrado"))?;
        // Arquivos que já não existem (apagados à mão) saem do grupo e da lista.
        drop_missing(&mut own, std::slice::from_ref(&group))?;
        let kept = group
            .members
            .iter()
            .find(|m| m.id == keep)
            .ok_or_else(|| IpcError::not_found("faixa mantida fora do grupo"))?;
        if !kept.path.exists() {
            return Err(IpcError::not_found("o arquivo mantido não existe mais"));
        }
        let kept_id = identity(group.level, &kept.path)
            .transpose()
            .map_err(|detail| IpcError { code: "io", detail })?;

        let mut trashed: Vec<(TrackId, PathBuf)> = Vec::new();
        let mut failed = Vec::new();
        // O hash guardado do mantido estava velho: grava o real para o grupo se desfazer.
        if let (Level::Identical, Some(h)) = (group.level, &kept_id)
            && kept.file_hash.as_ref() != Some(h)
        {
            duplicates::store_file_hash(&own, kept.id, h, now())?;
        }
        for m in group
            .members
            .iter()
            .filter(|m| m.id != keep && m.path.exists())
        {
            if let Some(h) = &kept_id {
                match identity(group.level, &m.path) {
                    Some(Ok(x)) if &x == h => {}
                    Some(Ok(x)) => {
                        // Não é cópia (o arquivo mudou depois do hash guardado): grava o hash
                        // real, e ele sai do grupo em vez de ficar preso nele para sempre.
                        if group.level == Level::Identical {
                            duplicates::store_file_hash(&own, m.id, &x, now())?;
                        }
                        failed.push(fail(m.id, "changed", &"conteúdo diferente"));
                        continue;
                    }
                    Some(Err(e)) => {
                        failed.push(fail(m.id, "io", &e));
                        continue;
                    }
                    None => {}
                }
            }
            match trash::delete(&m.path) {
                Ok(()) => trashed.push((m.id, m.path.clone())),
                Err(e) => failed.push(fail(m.id, "trash-failed", &e)),
            }
        }

        let (can_undo, can_redo) = state.with_db(|c| {
            duplicates::record_trashed(c, keep, &trashed, &Origin::User, now())?;
            edit::can_undo_redo(c)
        })?;
        Ok(ResolveReport {
            trashed: trashed.len(),
            failed,
            can_undo,
            can_redo,
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

/// "Limpar" da lista Para revisar: manda para a lixeira do SO os arquivos de todas as faixas
/// marcadas. Registra uma ação de arquivos (desfaz pelo Ctrl+Z, que restaura da lixeira); a marca
/// "Para revisar" continua nas faixas, então desfazer as devolve à lista.
#[tauri::command]
pub(crate) async fn review_clear(app: AppHandle) -> IpcResult<ResolveReport> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let marked = state.with_db(|c| duplicates::review_tracks(c))?;
        let mut trashed: Vec<(TrackId, PathBuf)> = Vec::new();
        let mut failed = Vec::new();
        for (id, path) in marked {
            // Arquivo que já não existe (apagado à mão): nada a mover, mas sai da lista.
            if !path.exists() {
                trashed.push((id, path));
                continue;
            }
            match trash::delete(&path) {
                Ok(()) => trashed.push((id, path)),
                Err(e) => failed.push(fail(id, "trash-failed", &e)),
            }
        }
        let (can_undo, can_redo) = state.with_db(|c| {
            let args = format!(r#"{{"count":{}}}"#, trashed.len());
            duplicates::record_trashed_as(
                c,
                &trashed,
                &Origin::User,
                now(),
                ("history-review-clear", &args, "library"),
            )?;
            edit::can_undo_redo(c)
        })?;
        Ok(ResolveReport {
            trashed: trashed.len(),
            failed,
            can_undo,
            can_redo,
        })
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?
}

/// Restaura da lixeira os arquivos de `paths` (o mais recente de cada caminho).
#[cfg(not(target_os = "macos"))]
fn restore(paths: &[PathBuf]) -> Result<(), String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let mut chosen = Vec::new();
    for p in paths {
        let found = items
            .iter()
            .filter(|i| i.original_path() == *p)
            .max_by_key(|i| i.time_deleted)
            .ok_or_else(|| format!("{} não está na lixeira", p.display()))?;
        chosen.push(found.clone());
    }
    trash::os_limited::restore_all(chosen).map_err(|e| e.to_string())
}

/// A biblioteca de lixeira não restaura itens no macOS: o usuário recupera pelo Finder.
#[cfg(target_os = "macos")]
fn restore(_paths: &[PathBuf]) -> Result<(), String> {
    Err("restaurar da lixeira não é suportado no macOS: recupere os arquivos pelo Finder".into())
}

fn delete_all(paths: &[PathBuf]) -> Result<(), String> {
    for p in paths {
        if Path::new(p).exists() {
            trash::delete(p).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Desfaz (`redo = false`) ou refaz uma ação de arquivos da pilha do Ctrl+Z: mexe nos arquivos
/// (pela lixeira do SO) e só depois no banco. Serve a ações de lixeira (duplicatas) e de criação
/// (conversão): desfazer uma lixeira restaura os arquivos; desfazer uma criação os remove.
/// Devolve `None` se a próxima ação da pilha não é de arquivos.
pub(crate) fn file_history_step(state: &AppState, redo: bool) -> IpcResult<Option<ChangeResult>> {
    let Some(action) = state.with_db(|c| duplicates::next_file_action(c, redo))? else {
        return Ok(None);
    };
    let files = state.with_db(|c| duplicates::action_files(c, action))?;
    let paths: Vec<PathBuf> = files.iter().map(|f| f.path.clone()).collect();
    let trashed_op = files.first().is_some_and(|f| f.op == "trash");
    // Desfazer lixeira = arquivos voltam; refazer criação = voltam; os outros dois somem.
    let present_after = trashed_op != redo;
    let moved = if present_after {
        restore(&paths)
    } else {
        delete_all(&paths)
    };
    if let Err(e) = moved {
        tracing::error!(erro = %e, "falha ao mexer nos arquivos da lixeira");
        return Err(IpcError {
            code: "restore-failed",
            detail: e,
        });
    }
    state
        .with_db(|c| {
            let tracks = duplicates::set_files_state(c, action, !redo, present_after, now())?;
            let (key, args) = duplicates::action_description(c, action)?;
            let mut res = change_result(c, None)?;
            res.rows = query::tracks_by_ids(c, &tracks)?;
            res.action = Some(edit::ActionSummary {
                id: action,
                description_key: key,
                args_json: args,
                tracks,
            });
            Ok(res)
        })
        .map(Some)
}
