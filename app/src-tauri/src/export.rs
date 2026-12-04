//! Exportação (spec §9): prévia ao vivo e cópia dos arquivos para a estrutura montada pelo
//! usuário. Só **copia** (o original nunca é tocado) e nunca sobrescreve um arquivo diferente.
//! A execução vira uma ação do histórico: Ctrl+Z manda as cópias para a lixeira.
//!
//! **Incremental** (spec §9.4): na segunda vez para o mesmo destino, o que já está lá com o
//! mesmo tamanho fica como está. Uma cópia que o DJPro fez antes e que mudou (tags regravadas,
//! arquivo trocado) vai para a lixeira e é copiada de novo, numa ação própria do histórico.
//! Arquivo de outra origem no caminho continua intocado (falha `exists`).
//!
//! **Perfis** (spec §9.4): configurações nomeadas salvas na área de trabalho
//! ([`djpro_db::export_profiles`]).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use djpro_core::{
    history::Origin,
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    export::{self, ExportRow},
    export_profiles::{self, Profile, ProfilePatch},
};
use djpro_export::{ExportConfig, ExportTrack, Node, Plan, plan, tree};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    library::{ChangeResult, change_result},
    playlists::Created,
    state::{AppState, guard},
};

fn to_track(r: &ExportRow) -> ExportTrack {
    let rel = Path::new(&r.rel_path);
    ExportTrack {
        id: r.id.0,
        src: r.path.clone(),
        file_size: r.file_size,
        rel_dir: rel
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default(),
        orig_stem: rel
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        ext: rel
            .extension()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        title: r.title.clone(),
        artist: r.artist.clone(),
        genre: r.genre.clone(),
        bpm: r.bpm,
        key: r.key.clone(),
        rating: r.rating,
        year: r.year,
        version: r.version.clone(),
    }
}

fn make_plan(state: &AppState, config: &ExportConfig, ids: Option<&[TrackId]>) -> IpcResult<Plan> {
    let rows = state.with_db(|c| export::tracks(c, ids))?;
    let tracks: Vec<ExportTrack> = rows.iter().map(to_track).collect();
    Ok(plan(&tracks, config))
}

#[derive(Debug, Serialize)]
pub(crate) struct Sample {
    from: String,
    to: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct PreviewDto {
    total: usize,
    bytes: i64,
    conflicts: usize,
    too_long: usize,
    tree: Node,
    /// Alguns "antes → depois" para a lista de exemplo.
    samples: Vec<Sample>,
    /// Situação no destino escolhido (`None` sem destino).
    incremental: Option<Incremental>,
}

/// Quanto de uma exportação repetida já está no destino.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Incremental {
    /// Ainda não estão lá: serão copiadas.
    fresh: usize,
    /// Já estão lá iguais: ficam como estão.
    unchanged: usize,
    /// Cópias antigas do DJPro que mudaram: vão para a lixeira e são copiadas de novo.
    changed: usize,
    /// Outro arquivo ocupa o caminho: não é tocado (a faixa não é copiada).
    blocked: usize,
    /// Bytes que serão copiados de fato.
    bytes: i64,
}

/// Como um item do plano está no destino.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtDest {
    Missing,
    Same,
    OurOld,
    Foreign,
}

fn at_dest(conn: &rusqlite::Connection, target: &Path, size: i64) -> AtDest {
    match std::fs::metadata(target) {
        Err(_) => AtDest::Missing,
        Ok(m) if i64::try_from(m.len()).ok() == Some(size) => AtDest::Same,
        Ok(_) => {
            if export::is_our_copy(conn, &target.to_string_lossy()).unwrap_or(false) {
                AtDest::OurOld
            } else {
                AtDest::Foreign
            }
        }
    }
}

fn target_of(dest: &Path, dest_rel: &str) -> PathBuf {
    dest_rel
        .split('/')
        .fold(dest.to_path_buf(), |a, c| a.join(c))
}

fn incremental(state: &AppState, p: &Plan, dest: &Path) -> IpcResult<Incremental> {
    state.with_db(|c| {
        let mut inc = Incremental::default();
        for item in &p.items {
            match at_dest(c, &target_of(dest, &item.dest_rel), item.size) {
                AtDest::Missing => {
                    inc.fresh += 1;
                    inc.bytes += item.size;
                }
                AtDest::Same => inc.unchanged += 1,
                AtDest::OurOld => {
                    inc.changed += 1;
                    inc.bytes += item.size;
                }
                AtDest::Foreign => inc.blocked += 1,
            }
        }
        Ok(inc)
    })
}

/// Quantos exemplos "antes → depois" a prévia traz.
const SAMPLE_PAIRS: usize = 12;

/// Prévia da exportação: a árvore de pastas real com as faixas da biblioteca (ou só `ids`).
/// Não toca em nenhum arquivo.
#[tauri::command]
pub(crate) fn export_preview(
    state: State<'_, AppState>,
    config: ExportConfig,
    root_name: String,
    ids: Option<Vec<TrackId>>,
    destination: Option<String>,
) -> IpcResult<PreviewDto> {
    let p = make_plan(&state, &config, ids.as_deref())?;
    let incremental = match destination.as_deref().map(str::trim) {
        Some(d) if !d.is_empty() && Path::new(d).is_dir() => {
            Some(incremental(&state, &p, Path::new(d))?)
        }
        _ => None,
    };
    let samples = p
        .items
        .iter()
        .take(SAMPLE_PAIRS)
        .map(|i| Sample {
            from: i
                .src
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            to: i.dest_rel.clone(),
        })
        .collect();
    Ok(PreviewDto {
        total: p.items.len(),
        bytes: p.items.iter().map(|i| i.size).sum(),
        conflicts: p.conflicts,
        too_long: p.too_long,
        tree: tree(&p, &root_name),
        samples,
        incremental,
    })
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Failure {
    id: i64,
    /// `exists` (já havia um arquivo diferente com o nome) ou um código de erro (`io`...).
    code: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ExportDone {
    copied: usize,
    /// Já estavam no destino com o mesmo tamanho (exportação incremental).
    unchanged: usize,
    /// Cópias antigas que mudaram e foram trocadas (as antigas foram para a lixeira).
    replaced: usize,
    failed: Vec<Failure>,
    canceled: bool,
    bytes: i64,
    can_undo: bool,
}

/// Inicia a exportação. Retorna na hora; andamento em `export://progress`, fim em
/// `export://done` (ou `export://failed`).
#[tauri::command]
pub(crate) fn export_start(
    app: AppHandle,
    state: State<'_, AppState>,
    config: ExportConfig,
    destination: String,
    ids: Option<Vec<TrackId>>,
) -> IpcResult<()> {
    lock(&state).as_ref().ok_or_else(IpcError::no_workspace)?;
    if destination.trim().is_empty() {
        return Err(IpcError {
            code: "invalid-value",
            detail: "destino vazio".into(),
        });
    }
    let cancel = {
        let mut running = guard(&state.export);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    std::thread::Builder::new()
        .name("export".into())
        .spawn(move || {
            let result = run(
                &app,
                &config,
                &PathBuf::from(&destination),
                ids.as_deref(),
                &cancel,
            );
            *guard(&app.state::<AppState>().export) = None;
            let emitted = match result {
                Ok(done) => app.emit("export://done", done),
                Err(e) => app.emit("export://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da exportação");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn export_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.export).as_ref() {
        t.cancel();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Copied,
    Unchanged,
}

/// Copia um arquivo para `dst` via temporário. Nunca sobrescreve: se já existe com o mesmo
/// tamanho conta como já exportado; com tamanho diferente, é recusado.
fn copy_one(src: &Path, dst: &Path, size: i64) -> Result<Outcome, &'static str> {
    if let Ok(meta) = std::fs::metadata(dst) {
        return if i64::try_from(meta.len()).ok() == Some(size) {
            Ok(Outcome::Unchanged)
        } else {
            Err("exists")
        };
    }
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|_| "io")?;
    }
    let tmp = dst.with_file_name(format!(
        ".{}.djpro-tmp",
        dst.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    let copied = std::fs::copy(src, &tmp).map_err(|e| {
        tracing::warn!(erro = %e, "falha ao copiar");
        "io"
    });
    let result = copied.and_then(|n| {
        if i64::try_from(n).ok() == Some(size) || size == 0 {
            std::fs::rename(&tmp, dst).map_err(|_| "io")
        } else {
            Err("io")
        }
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map(|()| Outcome::Copied)
}

fn run(
    app: &AppHandle,
    config: &ExportConfig,
    dest: &Path,
    ids: Option<&[TrackId]>,
    cancel: &CancelToken,
) -> IpcResult<ExportDone> {
    let state = app.state::<AppState>();
    let p = make_plan(&state, config, ids)?;
    let total = p.items.len() as u64;

    let (mut copied, mut unchanged, mut bytes) = (Vec::new(), 0usize, 0i64);
    let (mut failed, mut replaced) = (Vec::new(), Vec::new());
    for (n, item) in p.items.iter().enumerate() {
        if cancel.is_canceled() {
            break;
        }
        let target = target_of(dest, &item.dest_rel);
        let mut outcome = copy_one(&item.src, &target, item.size);
        // Cópia antiga do próprio DJPro que mudou: a antiga vai para a lixeira e copia de novo.
        if outcome == Err("exists")
            && state.with_db(|c| Ok(at_dest(c, &target, item.size)))? == AtDest::OurOld
        {
            outcome = match trash::delete(&target) {
                Ok(()) => {
                    replaced.push(target.clone());
                    copy_one(&item.src, &target, item.size)
                }
                Err(e) => {
                    tracing::warn!(erro = %e, "falha ao mandar a cópia antiga para a lixeira");
                    Err("io")
                }
            };
        }
        match outcome {
            Ok(Outcome::Copied) => {
                bytes += item.size;
                copied.push((Some(TrackId(item.id)), target));
            }
            Ok(Outcome::Unchanged) => unchanged += 1,
            Err(code) => failed.push(Failure { id: item.id, code }),
        }
        let _ = app.emit(
            "export://progress",
            JobProgress {
                done: n as u64 + 1,
                total: Some(total),
                stage_key: "job-export".into(),
            },
        );
    }

    let now = jiff::Timestamp::now().as_second();
    let dest_text = dest.to_string_lossy().into_owned();
    let can_undo = state.with_db(|c| {
        // As antigas primeiro: o Ctrl+Z tira as cópias novas e depois devolve as antigas.
        export::record_replaced(c, &replaced, &dest_text, &Origin::User, now)?;
        export::record_exported(c, &copied, "history-export", &dest_text, &Origin::User, now)?;
        Ok(djpro_db::edit::can_undo_redo(c)?.0)
    })?;
    Ok(ExportDone {
        copied: copied.len(),
        unchanged,
        replaced: replaced.len(),
        failed,
        canceled: cancel.is_canceled(),
        bytes,
        can_undo,
    })
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

#[tauri::command]
pub(crate) fn export_profiles(state: State<'_, AppState>) -> IpcResult<Vec<Profile>> {
    state.with_db(|c| export_profiles::list(c))
}

/// Salva a configuração atual (JSON) como perfil.
#[tauri::command]
pub(crate) fn export_profile_create(
    state: State<'_, AppState>,
    name: String,
    config: String,
    destination: String,
) -> IpcResult<Created> {
    state.with_db(|c| {
        let (id, a) = export_profiles::create(c, &name, &config, &destination, now())?;
        Ok(Created {
            id,
            change: change_result(c, Some(a))?,
        })
    })
}

/// Renomeia e/ou regrava a configuração e o destino de um perfil.
#[tauri::command]
pub(crate) fn export_profile_update(
    state: State<'_, AppState>,
    id: i64,
    patch: ProfilePatch,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = export_profiles::update(c, id, &patch, now())?;
        change_result(c, a)
    })
}

#[tauri::command]
pub(crate) fn export_profile_delete(
    state: State<'_, AppState>,
    id: i64,
) -> IpcResult<ChangeResult> {
    state.with_db(|c| {
        let a = export_profiles::delete(c, id, now())?;
        change_result(c, a)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn copies_incrementally_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.wav");
        std::fs::write(&src, b"audio!").unwrap();
        let dst = dir.path().join("out/House/a.wav");

        assert!(matches!(copy_one(&src, &dst, 6), Ok(Outcome::Copied)));
        assert_eq!(std::fs::read(&dst).unwrap(), b"audio!");
        // Segunda vez: já está lá com o mesmo tamanho.
        assert!(matches!(copy_one(&src, &dst, 6), Ok(Outcome::Unchanged)));
        // Arquivo diferente no destino: recusa e não mexe nele.
        std::fs::write(&dst, b"outro arquivo").unwrap();
        assert_eq!(copy_one(&src, &dst, 6).err(), Some("exists"));
        assert_eq!(std::fs::read(&dst).unwrap(), b"outro arquivo");
        // Origem inexistente: erro, sem temporário sobrando.
        let missing = dir.path().join("nada.wav");
        let dst2 = dir.path().join("out/b.wav");
        assert_eq!(copy_one(&missing, &dst2, 1).err(), Some("io"));
        assert!(!dir.path().join("out/.b.wav.djpro-tmp").exists());
    }

    #[test]
    fn classifies_what_is_already_at_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = djpro_db::open_in_memory().unwrap();
        let ours = dir.path().join("a.wav");
        let foreign = dir.path().join("b.wav");
        std::fs::write(&ours, b"velho").unwrap();
        std::fs::write(&foreign, b"de outro").unwrap();
        export::record_exported(
            &mut conn,
            &[(None, ours.clone())],
            "history-export",
            "x",
            &Origin::User,
            1,
        )
        .unwrap();
        assert_eq!(
            at_dest(&conn, &dir.path().join("c.wav"), 5),
            AtDest::Missing
        );
        assert_eq!(at_dest(&conn, &ours, 5), AtDest::Same);
        assert_eq!(at_dest(&conn, &ours, 9), AtDest::OurOld);
        assert_eq!(at_dest(&conn, &foreign, 9), AtDest::Foreign);
    }
}
