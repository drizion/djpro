//! Tela "Reconectar pastas" (spec §5.3, §7.8): trocar a raiz de uma pasta que mudou de lugar
//! (outro computador, outra letra de unidade) e procurar faixas ausentes em outras pastas.
//! O trabalho fica no núcleo (`djpro_scan::relocate` + `djpro_db::relocate`); aqui só se expõe
//! à UI. Cada religação é uma ação do histórico (dá para desfazer).

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use djpro_core::{
    history::Origin,
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    query::{self, TrackRow},
    relocate::{self, Skipped},
};
use djpro_scan::relocate::{Found, MatchLevel, audio_search, locate, match_audio, revalidate};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    error::{IpcError, IpcResult},
    file_pipeline,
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
    /// `rel-path`, `name-size`, `audio-hash`, `quick-hash` ou `file-hash`.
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
        MatchLevel::AudioHash => "audio-hash",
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
            let mut found = locate(&conn, None, &roots, &cancel)?;
            // Camada cara: o que as baratas não resolveram é reconhecido pelo hash do áudio.
            found.extend(find_by_audio(&app, &conn, &found, &roots, &cancel)?);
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

/// Decodifica os arquivos ainda sem dono e cruza o hash do áudio com o das faixas ausentes
/// (spec §13.5: leitura em ordem de caminho, 1 leitor em HD/USB, arquivo inteiro para a memória
/// e cálculo em paralelo num pool limitado; cada arquivo é lido e decodificado uma só vez).
fn find_by_audio(
    app: &AppHandle,
    conn: &rusqlite::Connection,
    cheap: &[Found],
    roots: &[PathBuf],
    cancel: &CancelToken,
) -> IpcResult<Vec<Found>> {
    let search = audio_search(conn, cheap, roots, cancel)?;
    if search.is_empty() || cancel.is_canceled() {
        return Ok(Vec::new());
    }
    let hashed = hash_files(&search.files, cancel, |done, total| {
        if done % 5 == 0 || done == total {
            let _ = app.emit(
                "relocate://progress",
                JobProgress {
                    done,
                    total: Some(total),
                    stage_key: "job-relocate-audio".into(),
                },
            );
        }
    })?;
    Ok(match_audio(&search.wanted, &hashed))
}

/// Hash do áudio de cada arquivo (`paths`), com a leitura do disco e o cálculo separados
/// (§13.5). Arquivos que não decodificam ficam de fora. `progress(feitos, total)`.
fn hash_files(
    paths: &[PathBuf],
    cancel: &CancelToken,
    mut progress: impl FnMut(u64, u64),
) -> IpcResult<Vec<(PathBuf, String)>> {
    // O id de cada item é a posição do arquivo em `paths`, qualquer que seja a ordem de leitura.
    let mut items: Vec<(TrackId, PathBuf)> = paths
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, p)| (TrackId(i64::try_from(i).unwrap_or(i64::MAX)), p))
        .collect();
    let plan = file_pipeline::plan(&mut items);
    let total = items.len() as u64;
    tracing::info!(
        arquivos = total,
        workers = plan.workers,
        leitores = plan.readers,
        ssd = plan.ssd,
        "busca por hash do áudio iniciada"
    );
    let mut hashed = Vec::new();
    let mut seen = 0_u64;
    file_pipeline::run(
        &items,
        cancel,
        plan.workers,
        plan.readers,
        "relocate-audio",
        |job| {
            let ext = job
                .path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_owned);
            let path = job.path.clone();
            let verified = match job.data {
                Ok(Some(bytes)) => djpro_audio::verify_bytes(bytes, ext.as_deref(), true),
                Ok(None) => djpro_audio::verify_file(&path, true),
                Err(e) => Err(e.into()),
            };
            verified.ok().and_then(|v| v.audio_hash)
        },
        |id, hash| {
            seen += 1;
            if let Some(h) = hash
                && let Some(p) = usize::try_from(id.0).ok().and_then(|i| paths.get(i))
            {
                hashed.push((p.clone(), h));
            }
            progress(seen, total);
            Ok(())
        },
    )?;
    Ok(hashed)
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

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::print_stdout
)]
mod tests {
    use std::time::Instant;

    use super::*;

    /// WAV mono de `seconds` s; `extra` vira um bloco `LIST` (como uma tag nova) antes do áudio:
    /// muda os bytes do arquivo sem mudar o áudio.
    fn write_wav(path: &Path, seed: u32, seconds: u32, extra: &[u8]) {
        let rate = 22_050_u32;
        let mut data = Vec::new();
        for i in 0..rate * seconds {
            let t = i as f32 / rate as f32;
            let hz = 200.0 + ((t * 3.0) as u32 * 37 + seed * 53) as f32 % 900.0;
            let v = ((std::f32::consts::TAU * hz * t).sin() * 0.5 * 32767.0) as i16;
            data.extend_from_slice(&v.to_le_bytes());
        }
        let mut list = Vec::new();
        if !extra.is_empty() {
            let mut body = b"INFOICMT".to_vec();
            body.extend_from_slice(&(extra.len() as u32).to_le_bytes());
            body.extend_from_slice(extra);
            if body.len() % 2 == 1 {
                body.push(0);
            }
            list.extend_from_slice(b"LIST");
            list.extend_from_slice(&(body.len() as u32).to_le_bytes());
            list.extend_from_slice(&body);
        }
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + list.len() as u32 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(&list);
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        std::fs::write(path, w).unwrap();
    }

    #[test]
    fn retagged_copy_has_the_same_audio_hash_and_other_music_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("a.wav");
        let retagged = dir.path().join("novo/a-retag.wav");
        let other = dir.path().join("b.wav");
        std::fs::create_dir_all(retagged.parent().unwrap()).unwrap();
        write_wav(&original, 1, 4, b"");
        write_wav(&retagged, 1, 4, b"Artista - Titulo");
        write_wav(&other, 2, 4, b"");
        assert_ne!(
            std::fs::read(&original).unwrap(),
            std::fs::read(&retagged).unwrap()
        );
        let paths = vec![original.clone(), retagged.clone(), other.clone()];
        let mut ticks = 0;
        let hashed = hash_files(&paths, &CancelToken::default(), |_, _| ticks += 1).unwrap();
        assert_eq!(ticks, 3);
        let of = |p: &PathBuf| hashed.iter().find(|(q, _)| q == p).unwrap().1.clone();
        assert_eq!(of(&original), of(&retagged));
        assert_ne!(of(&original), of(&other));
    }

    #[test]
    fn unreadable_files_are_left_out_and_cancel_stops_the_work() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("ok.wav");
        write_wav(&ok, 3, 4, b"");
        let broken = dir.path().join("quebrado.wav");
        std::fs::write(&broken, b"nao e um wav").unwrap();
        let hashed = hash_files(
            &[broken.clone(), ok.clone()],
            &CancelToken::default(),
            |_, _| {},
        )
        .unwrap();
        assert_eq!(hashed.len(), 1);
        assert_eq!(hashed[0].0, ok);

        let cancel = CancelToken::default();
        cancel.cancel();
        assert_eq!(
            hash_files(&[ok], &cancel, |_, _| {}).unwrap(),
            Vec::<(PathBuf, String)>::new()
        );
    }

    /// Benchmark manual: `cargo test -p djpro-app --release bench_religar_audio -- --ignored
    /// --nocapture`. `DJPRO_BENCH_DIR` aponta para uma pasta real (HD, pendrive); sem ela, gera
    /// arquivos sintéticos. Mostra arquivos por segundo e MB/s lidos.
    #[test]
    #[ignore = "benchmark manual"]
    fn bench_religar_audio() {
        let (dir, _keep);
        let root = if let Ok(d) = std::env::var("DJPRO_BENCH_DIR") {
            PathBuf::from(d)
        } else {
            dir = tempfile::tempdir().unwrap();
            for i in 0..40 {
                write_wav(&dir.path().join(format!("f{i:03}.wav")), i, 20, b"");
            }
            _keep = ();
            dir.path().to_path_buf()
        };
        let mut paths: Vec<PathBuf> = walkdir::WalkDir::new(&root)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .map(walkdir::DirEntry::into_path)
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .and_then(djpro_core::model::AudioFormat::from_extension)
                    .is_some()
            })
            .take(200)
            .collect();
        paths.sort();
        let bytes: u64 = paths
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .sum();
        let t = Instant::now();
        let hashed = hash_files(&paths, &CancelToken::default(), |_, _| {}).unwrap();
        let s = t.elapsed().as_secs_f64();
        println!(
            "religar por hash do áudio: {} arquivos ({} com hash), {:.1} MiB em {s:.2} s = {:.1} arq/s, {:.1} MiB/s",
            paths.len(),
            hashed.len(),
            bytes as f64 / 1_048_576.0,
            paths.len() as f64 / s,
            bytes as f64 / 1_048_576.0 / s,
        );
    }
}
