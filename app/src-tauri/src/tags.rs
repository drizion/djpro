//! Gravação das edições nas tags dos arquivos (spec §10.6).
//!
//! Para cada faixa pendente: guarda as tags originais (só na primeira vez), grava com
//! `djpro-tags` (cópia + troca atômica) e, no fim, dá baixa em todas de uma vez junto com o
//! registro no histórico. Uma faixa que falha não impede as outras.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::time::UNIX_EPOCH;

use djpro_core::{history::Origin, ids::TrackId, jobs::CancelToken};
use djpro_db::{
    query::{self, TrackRow},
    writeback::{self, PendingTags, Written},
};
use djpro_tags::TagWrite;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    error::{IpcError, IpcResult},
    genres::GenreTagMode,
    state::{AppState, guard},
};

#[derive(Debug, Serialize)]
pub(crate) struct WriteFailure {
    id: i64,
    /// Código estável (`erro-<código>`).
    code: &'static str,
}

#[derive(Debug, Serialize)]
pub(crate) struct WriteReport {
    /// Arquivos alterados.
    written: usize,
    /// Já estavam iguais ao banco; só saíram da lista de pendentes.
    unchanged: usize,
    failed: Vec<WriteFailure>,
    /// O usuário parou a gravação: o que já foi gravado fica registrado, o resto continua pendente.
    canceled: bool,
    /// Quantas faixas estavam na fila.
    total: usize,
    /// Linhas atualizadas (sem a marca de pendente) e as pendências que restaram.
    rows: Vec<TrackRow>,
    pending: i64,
}

/// Quantas faixas têm alterações não gravadas.
#[tauri::command]
pub(crate) fn tags_pending(state: tauri::State<'_, AppState>) -> IpcResult<i64> {
    state.with_db(|c| writeback::pending_count(c))
}

/// Andamento da gravação (`tags://progress`): uma faixa por vez, na ordem da fila.
#[derive(Debug, Clone, Serialize)]
struct TagsProgress {
    done: usize,
    total: usize,
    failed: usize,
    /// Nome do arquivo que acabou de ser gravado.
    file: String,
}

/// Grava as tags das faixas pendentes (`ids`) ou de todas (`None`). Emite `tags://progress` a
/// cada arquivo e pode ser interrompida por [`tags_cancel`]: o arquivo em gravação termina
/// (a troca é atômica) e as faixas seguintes continuam pendentes.
#[tauri::command]
pub(crate) async fn tags_write(
    app: AppHandle,
    ids: Option<Vec<TrackId>>,
    genre_tag: Option<GenreTagMode>,
) -> IpcResult<WriteReport> {
    let cancel = {
        let state = app.state::<AppState>();
        let mut running = guard(&state.tags);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mode = genre_tag.unwrap_or_default();
        run(
            &handle.state::<AppState>(),
            ids.as_deref(),
            mode,
            &cancel,
            &|p| {
                let _ = handle.emit("tags://progress", p);
            },
        )
    })
    .await
    .map_err(|e| IpcError::internal(&e.to_string()))?;
    *guard(&app.state::<AppState>().tags) = None;
    result
}

/// Interrompe a gravação em andamento depois do arquivo atual.
#[tauri::command]
pub(crate) fn tags_cancel(state: tauri::State<'_, AppState>) {
    if let Some(t) = guard(&state.tags).as_ref() {
        t.cancel();
    }
}

fn to_write(p: &PendingTags) -> TagWrite {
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

/// O que fazer com a capa do arquivo: só mexe se ela foi trocada/removida no DJPro.
fn artwork_write(
    state: &AppState,
    p: &PendingTags,
) -> Result<djpro_tags::artwork::ArtworkWrite, IpcError> {
    use djpro_tags::artwork::ArtworkWrite;
    if !p.artwork_edited {
        return Ok(ArtworkWrite::Keep);
    }
    let Some(a) = &p.artwork else {
        return Ok(ArtworkWrite::Remove);
    };
    let cache = cache_dir(state)?;
    Ok(ArtworkWrite::Set(crate::artwork::read_bytes(&cache, a)?))
}

fn cache_dir(state: &AppState) -> Result<std::path::PathBuf, IpcError> {
    crate::commands::lock(state)
        .as_ref()
        .map(djpro_core::workspace::Workspace::cache_dir)
        .ok_or_else(IpcError::no_workspace)
}

/// Guarda a capa que está no arquivo antes de trocá-la, para o backup poder restaurá-la.
fn backup_artwork(state: &AppState, p: &PendingTags) -> Result<Option<String>, IpcError> {
    let Some(data) = djpro_tags::artwork::embedded(&p.path)? else {
        return Ok(None);
    };
    let cache = cache_dir(state)?;
    let conn = djpro_db::open(&cache)?;
    // Imagem que nem é válida fica sem backup no cache, mas não impede de gravar a nova.
    Ok(crate::artwork::store(&cache, &conn, data, false)
        .inspect_err(|e| tracing::warn!(faixa = p.id.0, erro = %e.detail, "capa original ilegível"))
        .ok()
        .map(|a| a.hash))
}

fn run(
    state: &AppState,
    ids: Option<&[TrackId]>,
    genre_tag: GenreTagMode,
    cancel: &CancelToken,
    progress: &dyn Fn(&TagsProgress),
) -> IpcResult<WriteReport> {
    let mut pending = state.with_db(|c| writeback::pending_tags(c, ids))?;
    if genre_tag != GenreTagMode::Style {
        let ids: Vec<TrackId> = pending.iter().map(|p| p.id).collect();
        let families = state.with_db(|c| writeback::genre_families(c, &ids))?;
        for p in &mut pending {
            if let (Some(g), Some(f)) = (p.genre.as_deref(), families.get(&p.id)) {
                p.genre = Some(genre_tag.tag(g, Some(f)));
            }
        }
    }

    let mut written = Vec::new();
    let mut changed = 0;
    let mut failed = Vec::new();
    let total = pending.len();
    let mut canceled = false;
    for (i, p) in pending.iter().enumerate() {
        if cancel.is_canceled() {
            canceled = true;
            break;
        }
        match write_one(state, p) {
            Ok((stamp, did_change)) => {
                written.push(stamp);
                changed += usize::from(did_change);
            }
            Err(code) => failed.push(WriteFailure { id: p.id.0, code }),
        }
        progress(&TagsProgress {
            done: i + 1,
            total,
            failed: failed.len(),
            file: p
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        });
    }

    let now = jiff::Timestamp::now().as_second();
    state.with_db(|c| writeback::mark_written(c, &written, &Origin::User, now))?;
    let touched: Vec<TrackId> = written.iter().map(|w| w.id).collect();
    let (rows, pending_left) = state.with_db(|c| {
        Ok((
            query::tracks_by_ids(c, &touched)?,
            writeback::pending_count(c)?,
        ))
    })?;
    Ok(WriteReport {
        written: changed,
        unchanged: written.len() - changed,
        failed,
        canceled,
        total,
        rows,
        pending: pending_left,
    })
}

/// Backup das originais + gravação de uma faixa. Devolve o carimbo do arquivo e se mudou.
fn write_one(state: &AppState, p: &PendingTags) -> Result<(Written, bool), &'static str> {
    let fail = |what: &str, e: &dyn std::fmt::Display, code: &'static str| {
        // Erro de arquivo do usuário (permissão negada, corrompido): a UI mostra o código; não vai ao
        // Sentry (RUST-C/E).
        tracing::info!(faixa = p.id.0, erro = %e, "{what}");
        code
    };
    // O arquivo é lido uma vez (spec §13.5): as tags originais e o conteúdo para a gravação.
    let loaded = djpro_tags::load(&p.path).map_err(|e| fail("ler tags", &e, e.code()))?;
    let mut original = loaded.original().clone();
    let artwork = artwork_write(state, p).map_err(|e| fail("ler capa", &e.detail, e.code))?;
    if p.artwork_edited {
        original.artwork_hash = backup_artwork(state, p)
            .map_err(|e| fail("guardar capa original", &e.detail, e.code))?;
    }
    let blob = serde_json::to_vec(&original).map_err(|e| fail("serializar backup", &e, "io"))?;
    state
        .with_db(|c| writeback::save_original_tags(c, p.id, &blob))
        .map_err(|e| fail("guardar backup", &e.detail, e.code))?;

    let write = TagWrite {
        artwork,
        ..to_write(p)
    };
    let did_change = loaded
        .write(&write)
        .map_err(|e| fail("gravar tags", &e, e.code()))?;

    let meta = std::fs::metadata(&p.path).map_err(|e| fail("ler arquivo", &e, "io"))?;
    let secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    Ok((
        Written {
            id: p.id,
            file_size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
            mtime: secs,
        },
        did_change,
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_possible_truncation)]
pub(crate) mod tests_support {
    use std::path::Path;

    /// WAV mínimo, válido para o lofty.
    pub(crate) fn wav(path: &Path) {
        let data = vec![0u8; 8820];
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        for v in [16u32, 0x0001_0001, 44_100, 88_200, 0x0010_0002] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        std::fs::write(path, w).unwrap();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_possible_truncation)]
mod tests {
    use std::path::Path;

    use djpro_db::{
        edit::{self, Edit, Field},
        library::{ScannedTrack, ensure_source, upsert_scanned},
    };

    use super::*;

    use super::tests_support::wav;

    fn setup(dir: &Path, files: &[(&str, bool)]) -> (AppState, Vec<TrackId>) {
        let state = AppState::default();
        let mut conn = djpro_db::open_in_memory().unwrap();
        let root = dir.to_string_lossy().into_owned();
        let src = ensure_source(&conn, &root, 0).unwrap();
        let tracks: Vec<_> = files
            .iter()
            .map(|(name, ok)| {
                let p = dir.join(name);
                if *ok {
                    wav(&p);
                } else {
                    std::fs::write(&p, b"nao e audio").unwrap();
                }
                ScannedTrack {
                    rel_path: (*name).into(),
                    quick_hash: (*name).into(),
                    format: "wav".into(),
                    title: Some((*name).into()),
                    ..Default::default()
                }
            })
            .collect();
        let tx = conn.transaction().unwrap();
        upsert_scanned(&tx, src, &tracks, 0).unwrap();
        tx.commit().unwrap();
        let ids: Vec<_> = tracks
            .iter()
            .map(|t| {
                TrackId(
                    conn.query_row(
                        "SELECT id FROM track WHERE rel_path = ?1",
                        [&t.rel_path],
                        |r| r.get(0),
                    )
                    .unwrap(),
                )
            })
            .collect();
        edit::apply(
            &mut conn,
            &ids,
            &[
                Edit {
                    field: Field::Genre,
                    value: Some("House".into()),
                },
                Edit {
                    field: Field::Rating,
                    value: Some("5".into()),
                },
            ],
            &Origin::User,
            Some("library"),
            1,
        )
        .unwrap();
        *crate::state::guard(&state.db) = Some(conn);
        (state, ids)
    }

    #[test]
    fn writes_tags_backs_up_originals_and_clears_pending() {
        let dir = tempfile::tempdir().unwrap();
        let (state, ids) = setup(dir.path(), &[("a.wav", true), ("b.wav", true)]);

        let report = run(
            &state,
            None,
            GenreTagMode::Style,
            &CancelToken::default(),
            &|_| (),
        )
        .unwrap();
        assert_eq!(
            (report.written, report.unchanged, report.pending),
            (2, 0, 0)
        );
        assert!(report.failed.is_empty());
        assert!(report.rows.iter().all(|r| !r.dirty));

        let tags = djpro_tags::read(&dir.path().join("a.wav")).unwrap().tags;
        assert_eq!(tags.genre.as_deref(), Some("House"));
        assert_eq!(tags.rating, Some(5));

        state
            .with_db(|c| {
                assert!(writeback::original_tags(c, ids[0])?.is_some());
                let hist =
                    djpro_db::history::for_entity(c, djpro_core::history::Entity::Track, ids[0].0)?;
                assert!(hist.iter().any(|h| h.field == "file-tags"));
                Ok(())
            })
            .unwrap();

        // Sem pendências, nada a fazer.
        let again = run(
            &state,
            None,
            GenreTagMode::Style,
            &CancelToken::default(),
            &|_| (),
        )
        .unwrap();
        assert_eq!(
            (again.written, again.unchanged, again.failed.len()),
            (0, 0, 0)
        );
    }

    #[test]
    fn reports_progress_per_file_and_stops_when_canceled() {
        let dir = tempfile::tempdir().unwrap();
        let (state, _) = setup(
            dir.path(),
            &[("a.wav", true), ("b.wav", true), ("c.wav", true)],
        );

        // Cancela depois do primeiro arquivo: o segundo e o terceiro ficam pendentes.
        let cancel = CancelToken::default();
        let seen = std::cell::RefCell::new(Vec::new());
        let report = run(&state, None, GenreTagMode::Style, &cancel, &|p| {
            seen.borrow_mut().push((p.done, p.total));
            cancel.cancel();
        })
        .unwrap();
        assert_eq!(*seen.borrow(), vec![(1, 3)]);
        assert!(report.canceled);
        assert_eq!((report.total, report.written, report.pending), (3, 1, 2));

        // Continuar depois grava o que faltou.
        let rest = run(
            &state,
            None,
            GenreTagMode::Style,
            &CancelToken::default(),
            &|_| (),
        )
        .unwrap();
        assert_eq!((rest.written, rest.pending, rest.canceled), (2, 0, false));
    }

    #[test]
    fn writes_the_new_cover_and_keeps_the_original_in_the_backup() {
        use djpro_tags::artwork::{ArtworkWrite, embedded, tests_png};
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("musicas");
        std::fs::create_dir_all(&music).unwrap();
        let file = music.join("a.wav");
        wav(&file);
        let old = tests_png(30, 30);
        djpro_tags::write(
            &file,
            &TagWrite {
                artwork: ArtworkWrite::Set(old.clone()),
                ..TagWrite::default()
            },
        )
        .unwrap();

        let state = AppState::default();
        let ws = djpro_core::workspace::Workspace::create(dir.path().join("t.djpro"), "T").unwrap();
        let cache = ws.cache_dir();
        state.set_workspace(ws).unwrap();
        let new = state
            .with_db(|c| {
                let src = ensure_source(c, &music.to_string_lossy(), 0)?;
                let tx = c.transaction()?;
                upsert_scanned(
                    &tx,
                    src,
                    &[ScannedTrack {
                        rel_path: "a.wav".into(),
                        quick_hash: "a".into(),
                        format: "wav".into(),
                        ..Default::default()
                    }],
                    0,
                )?;
                tx.commit()?;
                Ok(())
            })
            .and_then(|()| {
                let conn = djpro_db::open(&cache)?;
                crate::artwork::store(&cache, &conn, tests_png(60, 60), true)
            })
            .unwrap();
        state
            .with_db(|c| {
                edit::apply(
                    c,
                    &[TrackId(1)],
                    &[Edit {
                        field: Field::Artwork,
                        value: Some(new.id.0.to_string()),
                    }],
                    &Origin::User,
                    None,
                    1,
                )
            })
            .unwrap()
            .unwrap();

        let report = run(
            &state,
            None,
            GenreTagMode::Style,
            &CancelToken::default(),
            &|_| (),
        )
        .unwrap();
        assert_eq!((report.written, report.failed.len()), (1, 0));
        let now_in_file = embedded(&file).unwrap().unwrap();
        assert_eq!(
            djpro_tags::artwork::inspect(&now_in_file).unwrap().width,
            60
        );

        // O backup aponta para a capa antiga, guardada no cache.
        let blob = state
            .with_db(|c| writeback::original_tags(c, TrackId(1)))
            .unwrap()
            .unwrap();
        let original: djpro_tags::TagData = serde_json::from_slice(&blob).unwrap();
        let hash = original.artwork_hash.unwrap();
        let saved = state
            .with_db(|c| djpro_db::artwork::by_hash(c, &hash))
            .unwrap()
            .unwrap();
        assert_eq!(crate::artwork::read_bytes(&cache, &saved).unwrap(), old);
    }

    #[test]
    fn a_broken_file_fails_alone_and_stays_pending() {
        let dir = tempfile::tempdir().unwrap();
        let (state, ids) = setup(dir.path(), &[("ok.wav", true), ("ruim.wav", false)]);

        let report = run(
            &state,
            None,
            GenreTagMode::Style,
            &CancelToken::default(),
            &|_| (),
        )
        .unwrap();
        assert_eq!(report.written, 1);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].id, ids[1].0);
        assert_eq!(report.pending, 1);
        // O arquivo quebrado não foi alterado nem deixou temporário.
        assert_eq!(
            std::fs::read(dir.path().join("ruim.wav")).unwrap(),
            b"nao e audio"
        );
        assert!(!dir.path().join(".ruim.wav.djpro-tmp").exists());
    }
}
