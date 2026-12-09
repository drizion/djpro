//! Conversão WAV → MP3 320 (spec §8, preset "Compatível XDJ").
//!
//! O MP3 fica ao lado do original, com o mesmo nome. Nunca sobrescreve: se já existe um arquivo
//! com esse nome, a faixa é pulada. O original é sempre mantido. Os metadados são copiados para
//! o MP3 em ID3v2.3 e o lote vira uma ação do histórico (Ctrl+Z manda os MP3 para a lixeira).
//! Falhas não interrompem o lote.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use djpro_core::{
    history::Origin,
    ids::TrackId,
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    conversion::{self, Candidate, Created},
    writeback::{self, PendingTags},
};
use djpro_tags::TagWrite;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    state::{AppState, guard},
};

#[derive(Debug, Deserialize)]
pub(crate) struct Options {
    /// Formatos de origem (`wav`, `aiff`, `flac`).
    formats: Vec<String>,
    /// Só estas faixas; `None` = todas dos formatos escolhidos.
    ids: Option<Vec<TrackId>>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Preview {
    tracks: usize,
    bytes: i64,
    estimated_bytes: i64,
    /// Faixas que já têm versão MP3 na biblioteca (não entram).
    already: usize,
}

/// Quantas faixas seriam convertidas e quanto espaço o resultado ocuparia.
#[tauri::command]
pub(crate) fn convert_preview(state: State<'_, AppState>, options: Options) -> IpcResult<Preview> {
    let (cands, already) =
        state.with_db(|c| conversion::candidates(c, &options.formats, options.ids.as_deref()))?;
    Ok(Preview {
        tracks: cands.len(),
        bytes: cands.iter().map(|c| c.file_size).sum(),
        estimated_bytes: cands.iter().map(conversion::estimated_mp3_bytes).sum(),
        already,
    })
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Failure {
    id: i64,
    /// Código estável (`erro-<código>`), ou `exists` se já havia um arquivo com o nome.
    code: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ConvertDone {
    converted: usize,
    failed: Vec<Failure>,
    canceled: bool,
    bytes_in: i64,
    bytes_out: i64,
    can_undo: bool,
}

pub(crate) fn to_write(p: &PendingTags) -> TagWrite {
    TagWrite {
        title: p.title.clone(),
        artist: p.artist.clone(),
        album: p.album.clone(),
        version: p.version.clone(),
        genre: p.genre.clone(),
        comment: p.comment.clone(),
        year: p.year,
        bpm: p.bpm,
        key: p.key.clone(),
        rating: p.rating,
        artwork: djpro_tags::artwork::ArtworkWrite::Keep,
    }
}

/// Capa do MP3: a da faixa, normalizada para CDJ/XDJ (JPEG quadrado ≤ 800 px, spec §8).
/// Sem capa, ou se a imagem sumiu do cache, o MP3 sai sem capa (não impede a conversão).
pub(crate) fn cover_for(
    cache: Option<&std::path::Path>,
    p: &PendingTags,
) -> djpro_tags::artwork::ArtworkWrite {
    use djpro_tags::artwork::{ArtworkWrite, normalize};
    let (Some(cache), Some(a)) = (cache, &p.artwork) else {
        return ArtworkWrite::Keep;
    };
    if let Some(Ok(data)) = crate::artwork::read_bytes(cache, a)
        .ok()
        .map(|d| normalize(&d))
    {
        ArtworkWrite::Set(data)
    } else {
        tracing::warn!(faixa = p.id.0, "capa indisponível para o MP3");
        ArtworkWrite::Keep
    }
}

/// Inicia a conversão. Retorna na hora; o andamento chega em `convert://progress` e o fim em
/// `convert://done` (ou `convert://failed`).
#[tauri::command]
pub(crate) fn convert_start(
    app: AppHandle,
    state: State<'_, AppState>,
    options: Options,
) -> IpcResult<()> {
    lock(&state).as_ref().ok_or_else(IpcError::no_workspace)?;
    let cancel = {
        let mut running = guard(&state.conversion);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    std::thread::Builder::new()
        .name("convert".into())
        .spawn(move || {
            let result = run(&app, &options, &cancel);
            *guard(&app.state::<AppState>().conversion) = None;
            let emitted = match result {
                Ok(done) => app.emit("convert://done", done),
                Err(e) => app.emit("convert://failed", e),
            };
            if let Err(e) = emitted {
                tracing::error!(error = %e, "falha ao emitir fim da conversão");
            }
        })
        .map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn convert_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.conversion).as_ref() {
        t.cancel();
    }
}

/// Converte um arquivo: MP3 ao lado, tags em ID3v2.3, e a leitura que o escaneamento faria.
fn convert_one(
    c: &Candidate,
    tags: &PendingTags,
    cache: Option<&std::path::Path>,
) -> Result<Created, &'static str> {
    let dst = djpro_audio::mp3::sibling_path(&c.path);
    if dst.exists() {
        return Err("exists");
    }
    djpro_audio::mp3::encode_mp3_320(&c.path, &dst).map_err(|e| {
        tracing::warn!(faixa = c.id.0, erro = %e, "falha ao converter");
        e.code()
    })?;
    // O MP3 já está pronto; se as tags falharem, é melhor não deixar um arquivo sem elas.
    let write = TagWrite {
        artwork: cover_for(cache, tags),
        ..to_write(tags)
    };
    if let Err(e) = djpro_tags::write_id3v23(&dst, &write) {
        tracing::warn!(faixa = c.id.0, erro = %e, "falha ao gravar tags no MP3");
        let _ = std::fs::remove_file(&dst);
        return Err(e.code());
    }
    let scanned = djpro_scan::scan_file(&c.root, &dst).ok_or_else(|| {
        let _ = std::fs::remove_file(&dst);
        "decode"
    })?;
    Ok(Created {
        original: c.id,
        meta_from: c.id,
        fill_from: Vec::new(),
        source_id: c.source_id,
        scanned,
        path: dst,
    })
}

fn run(app: &AppHandle, options: &Options, cancel: &CancelToken) -> IpcResult<ConvertDone> {
    let state = app.state::<AppState>();
    let (cands, _) =
        state.with_db(|c| conversion::candidates(c, &options.formats, options.ids.as_deref()))?;
    let ids: Vec<TrackId> = cands.iter().map(|c| c.id).collect();
    let tags = state.with_db(|c| writeback::tags_for(c, &ids))?;
    let total = cands.len() as u64;
    let cache = lock(&state)
        .as_ref()
        .map(djpro_core::workspace::Workspace::cache_dir);
    let cache = cache.as_deref();

    let (tx, rx) = std::sync::mpsc::channel();
    let (mut created, mut failed, mut seen) = (Vec::new(), Vec::new(), 0u64);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            cands
                .par_iter()
                .zip(tags.par_iter())
                .for_each_with(tx, |tx, (c, t)| {
                    if cancel.is_canceled() {
                        return;
                    }
                    let _ = tx.send((c.clone(), convert_one(c, t, cache)));
                });
        });
        for (c, result) in rx {
            match result {
                Ok(item) => created.push((c, item)),
                Err(code) => failed.push(Failure { id: c.id.0, code }),
            }
            seen += 1;
            let _ = app.emit(
                "convert://progress",
                JobProgress {
                    done: seen,
                    total: Some(total),
                    stage_key: "job-convert".into(),
                },
            );
        }
    });

    let bytes_in: i64 = created.iter().map(|(c, _)| c.file_size).sum();
    let bytes_out: i64 = created.iter().map(|(_, i)| i.scanned.file_size).sum();
    let items: Vec<Created> = created.into_iter().map(|(_, i)| i).collect();
    let now = jiff::Timestamp::now().as_second();
    let can_undo = state.with_db(|c| {
        conversion::record_created(c, &items, &Origin::User, now)?;
        Ok(djpro_db::edit::can_undo_redo(c)?.0)
    })?;
    Ok(ConvertDone {
        converted: items.len(),
        failed,
        canceled: cancel.is_canceled(),
        bytes_in,
        bytes_out,
        can_undo,
    })
}
