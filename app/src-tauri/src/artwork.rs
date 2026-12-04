//! Capas (spec §10.5): imagens no cache da área (`<cache>/artwork/`), leitura da capa embutida
//! em segundo plano e as fontes de uma capa nova (arquivo, área de transferência, pasta da faixa).
//!
//! Trocar a capa das faixas é uma edição comum (`tracks_update` com o campo `artwork` e o id da
//! imagem): entra no histórico, vale o Ctrl+Z e fica pendente até gravar as tags.
//!
//! Eventos da leitura em segundo plano:
//! - `artwork://progress` → [`JobProgress`]
//! - `artwork://done`     → [`ArtworkDone`]

// `#[tauri::command]` recebe argumentos e `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

use djpro_core::{
    history::Origin,
    ids::{ArtworkId, TrackId},
    jobs::{CancelToken, JobProgress},
};
use djpro_db::{
    artwork::{self, Artwork},
    edit::{self, Edit, Field},
    query,
};
use djpro_tags::artwork as img;
use rayon::prelude::*;
use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::lock,
    error::{IpcError, IpcResult},
    library::{ChangeResult, change_result},
    state::{AppState, guard},
};

/// Nomes de imagem procurados na pasta da faixa, em ordem de preferência.
const FOLDER_NAMES: [&str; 6] = ["cover", "folder", "front", "album", "artwork", "capa"];
const FOLDER_EXTS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn cache_dir(state: &AppState) -> IpcResult<PathBuf> {
    lock(state)
        .as_ref()
        .map(djpro_core::workspace::Workspace::cache_dir)
        .ok_or_else(IpcError::no_workspace)
}

/// Hash do conteúdo da imagem (nome do arquivo no cache e chave de deduplicação).
fn hash_of(data: &[u8]) -> String {
    blake3::hash(data).to_hex()[..32].to_owned()
}

/// Imagem já validada, pronta para ir ao cache.
struct Prepared {
    hash: String,
    info: img::ImageInfo,
    data: Vec<u8>,
    /// `None` se a miniatura já existe no cache.
    thumb: Option<Vec<u8>>,
}

/// Valida e prepara (miniatura incluída). A parte cara: pode rodar em paralelo.
fn prepare(dir: &Path, data: Vec<u8>) -> Result<Prepared, djpro_tags::Error> {
    let info = img::inspect(&data)?;
    let hash = hash_of(&data);
    let thumb = if dir.join(artwork::thumb_name(&hash)).is_file() {
        None
    } else {
        Some(img::thumbnail(&data)?)
    };
    Ok(Prepared {
        hash,
        info,
        data,
        thumb,
    })
}

/// Grava os arquivos que faltam no cache e registra a imagem no banco. Rodar em série.
fn commit(dir: &Path, conn: &Connection, p: &Prepared) -> IpcResult<Artwork> {
    std::fs::create_dir_all(dir).map_err(io)?;
    let full = dir.join(artwork::file_name(&p.hash, p.info.mime));
    if !full.is_file() {
        write_atomic(&full, &p.data)?;
    }
    if let Some(t) = &p.thumb {
        write_atomic(&dir.join(artwork::thumb_name(&p.hash)), t)?;
    }
    Ok(artwork::upsert(
        conn,
        &p.hash,
        p.info.mime,
        p.info.width,
        p.info.height,
    )?)
}

fn io(e: std::io::Error) -> IpcError {
    IpcError {
        code: "io",
        detail: e.to_string(),
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> IpcResult<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
}

/// Guarda uma imagem no cache (opcionalmente normalizada para CDJ/XDJ) e devolve o registro.
pub(crate) fn store(
    cache: &Path,
    conn: &Connection,
    data: Vec<u8>,
    normalize: bool,
) -> IpcResult<Artwork> {
    let data = if normalize {
        img::normalize(&data)?
    } else {
        data
    };
    let dir = cache.join(artwork::DIR);
    let p = prepare(&dir, data)?;
    commit(&dir, conn, &p)
}

/// Bytes da imagem completa no cache.
pub(crate) fn read_bytes(cache: &Path, a: &Artwork) -> IpcResult<Vec<u8>> {
    std::fs::read(
        cache
            .join(artwork::DIR)
            .join(artwork::file_name(&a.hash, &a.mime)),
    )
    .map_err(|e| IpcError {
        code: "artwork-missing",
        detail: e.to_string(),
    })
}

// ---------------------------------------------------------------------------------------------
// Leitura da capa embutida, em segundo plano

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ArtworkDone {
    /// Faixas lidas nesta rodada.
    checked: u64,
    /// Quantas tinham capa.
    found: u64,
    canceled: bool,
}

/// Começa a ler as capas embutidas que faltam (depois de abrir a área ou de escanear). Se já
/// está rodando ou não há nada a ler, não faz nada.
pub(crate) fn start_extraction(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(cache) = cache_dir(&state) else {
        return;
    };
    let cancel = {
        let mut running = guard(&state.artwork);
        if running.is_some() {
            return;
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("artwork".into())
        .spawn(move || {
            let result = extract(&cache, &cancel, &|p| {
                let _ = app.emit("artwork://progress", p);
            });
            *guard(&app.state::<AppState>().artwork) = None;
            match result {
                Ok(done) if done.checked > 0 => {
                    let _ = app.emit("artwork://done", done);
                }
                Ok(_) => {}
                Err(e) => tracing::warn!(erro = %e.detail, "falha ao ler as capas"),
            }
        });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "não foi possível iniciar a leitura das capas");
        *guard(&state.artwork) = None;
    }
}

/// Interrompe a leitura das capas (ex.: antes de fechar a área).
#[tauri::command]
pub(crate) fn artwork_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.artwork).as_ref() {
        t.cancel();
    }
}

fn extract(
    cache: &Path,
    cancel: &CancelToken,
    progress: &dyn Fn(&JobProgress),
) -> IpcResult<ArtworkDone> {
    let mut conn = djpro_db::open(cache)?;
    let pending = artwork::pending(&conn)?;
    let total = pending.len() as u64;
    let dir = cache.join(artwork::DIR);
    // Fila curta: as imagens ocupam memória até o banco registrar.
    let (tx, rx) = mpsc::sync_channel::<(TrackId, Option<Prepared>)>(32);
    let (mut checked, mut found) = (0u64, 0u64);
    let mut batch: Vec<(TrackId, Option<ArtworkId>)> = Vec::new();

    std::thread::scope(|scope| -> IpcResult<()> {
        let dir_ref = &dir;
        scope.spawn(move || {
            pending.par_iter().for_each_with(tx, |tx, (id, path)| {
                if cancel.is_canceled() {
                    return;
                }
                let prepared = match img::embedded(path) {
                    Ok(Some(data)) => prepare(dir_ref, data)
                        .inspect_err(|e| tracing::debug!(faixa = id.0, erro = %e, "capa inválida"))
                        .ok(),
                    Ok(None) => None,
                    Err(e) => {
                        tracing::debug!(faixa = id.0, erro = %e, "não foi possível ler a capa");
                        None
                    }
                };
                let _ = tx.send((*id, prepared));
            });
        });
        for (id, prepared) in rx {
            let art = match prepared {
                Some(p) => {
                    found += 1;
                    Some(commit(&dir, &conn, &p)?.id)
                }
                None => None,
            };
            batch.push((id, art));
            checked += 1;
            if batch.len() >= 200 {
                artwork::mark_checked(&mut conn, &batch)?;
                batch.clear();
                progress(&JobProgress {
                    done: checked,
                    total: Some(total),
                    stage_key: "job-artwork".into(),
                });
            }
        }
        Ok(())
    })?;
    artwork::mark_checked(&mut conn, &batch)?;
    Ok(ArtworkDone {
        checked,
        found,
        canceled: cancel.is_canceled(),
    })
}

// ---------------------------------------------------------------------------------------------
// Comandos

/// Pasta das imagens no cache, liberada para leitura pelo protocolo `asset:` (só ela, sem
/// subpastas). A UI monta `<pasta>/<hash>.thumb.jpg`.
#[tauri::command]
pub(crate) fn artwork_dir(app: AppHandle, state: State<'_, AppState>) -> IpcResult<String> {
    let dir = cache_dir(&state)?.join(artwork::DIR);
    std::fs::create_dir_all(&dir).map_err(io)?;
    app.asset_protocol_scope()
        .allow_directory(&dir, false)
        .map_err(|e| IpcError::internal(&e.to_string()))?;
    Ok(dir.to_string_lossy().into_owned())
}

/// Capa atual da faixa (tipo e dimensões), para o inspetor. `None` se não tem capa.
#[tauri::command]
pub(crate) fn artwork_info(
    state: State<'_, AppState>,
    track: TrackId,
) -> IpcResult<Option<Artwork>> {
    state.with_db(|c| Ok(artwork::for_tracks(c, &[track])?.pop().map(|(_, a)| a)))
}

/// Importa uma imagem escolhida pelo usuário (diálogo "Escolher imagem…").
#[tauri::command(async)]
pub(crate) fn artwork_import_file(
    state: State<'_, AppState>,
    path: PathBuf,
    normalize: bool,
) -> IpcResult<Artwork> {
    let cache = cache_dir(&state)?;
    let data = std::fs::read(&path).map_err(io)?;
    let conn = djpro_db::open(&cache)?;
    store(&cache, &conn, data, normalize)
}

/// Importa bytes de imagem (colar da área de transferência, arrastar). O corpo da chamada é a
/// imagem crua; o cabeçalho `normalize: 1` pede a versão para CDJ/XDJ.
#[tauri::command(async)]
pub(crate) fn artwork_import_bytes(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> IpcResult<Artwork> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err(IpcError {
            code: "image",
            detail: "corpo da chamada não é binário".into(),
        });
    };
    let normalize = request
        .headers()
        .get("normalize")
        .is_some_and(|v| v.as_bytes() == b"1");
    let cache = cache_dir(&state)?;
    let conn = djpro_db::open(&cache)?;
    store(&cache, &conn, data.clone(), normalize)
}

/// Procura uma imagem de capa na pasta da faixa (`cover.jpg`, `folder.jpg`…). `None` se não há.
#[tauri::command(async)]
pub(crate) fn artwork_from_folder(
    state: State<'_, AppState>,
    id: TrackId,
    normalize: bool,
) -> IpcResult<Option<Artwork>> {
    let file = state
        .with_db(|c| query::track_file(c, id))?
        .ok_or_else(|| IpcError::not_found("faixa sem arquivo"))?;
    let Some(found) = file.path.parent().and_then(find_in_folder) else {
        return Ok(None);
    };
    let cache = cache_dir(&state)?;
    let data = std::fs::read(&found).map_err(io)?;
    let conn = djpro_db::open(&cache)?;
    store(&cache, &conn, data, normalize).map(Some)
}

/// Primeira imagem de capa conhecida na pasta (nome sem diferenciar maiúsculas).
fn find_in_folder(dir: &Path) -> Option<PathBuf> {
    let files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    let matches = |p: &PathBuf, name: &str| {
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase());
        let ext = p.extension().map(|s| s.to_string_lossy().to_lowercase());
        stem.as_deref() == Some(name) && ext.is_some_and(|e| FOLDER_EXTS.contains(&e.as_str()))
    };
    FOLDER_NAMES
        .iter()
        .find_map(|name| files.iter().find(|p| matches(p, name)).cloned())
}

/// Normaliza a capa das faixas (JPEG quadrado ≤ 800 px, spec §10.5). Uma ação só no histórico;
/// faixas sem capa ou já normalizadas ficam como estão.
#[tauri::command(async)]
pub(crate) fn artwork_normalize(
    state: State<'_, AppState>,
    ids: Vec<TrackId>,
) -> IpcResult<ChangeResult> {
    let cache = cache_dir(&state)?;
    let current = state.with_db(|c| artwork::for_tracks(c, &ids))?;
    let conn = djpro_db::open(&cache)?;
    // A mesma imagem em várias faixas é normalizada uma vez só.
    let mut done: std::collections::HashMap<ArtworkId, ArtworkId> =
        std::collections::HashMap::new();
    let mut items = Vec::new();
    for (track, art) in current {
        let new_id = if let Some(n) = done.get(&art.id) {
            *n
        } else {
            let data = read_bytes(&cache, &art)?;
            let n = store(&cache, &conn, data, true)?.id;
            done.insert(art.id, n);
            n
        };
        if new_id != art.id {
            items.push((
                track,
                vec![Edit {
                    field: Field::Artwork,
                    value: Some(new_id.0.to_string()),
                }],
            ));
        }
    }
    drop(conn);
    state.with_db(|c| {
        let a = edit::apply_each(
            c,
            &items,
            "history-artwork-normalize",
            &Origin::User,
            Some("library"),
            now(),
        )?;
        change_result(c, a)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn store_dedupes_and_writes_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let conn = djpro_db::open(dir.path()).unwrap();
        let png = img::tests_png(600, 300);
        let a = store(dir.path(), &conn, png.clone(), false).unwrap();
        let b = store(dir.path(), &conn, png, false).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(
            (a.mime.as_str(), a.width, a.height),
            ("image/png", 600, 300)
        );
        let art = dir.path().join(artwork::DIR);
        assert!(art.join(artwork::thumb_name(&a.hash)).is_file());
        assert!(art.join(artwork::file_name(&a.hash, &a.mime)).is_file());
        assert_ne!(read_bytes(dir.path(), &a).unwrap(), Vec::<u8>::new());

        let n = store(dir.path(), &conn, img::tests_png(600, 300), true).unwrap();
        assert_ne!(n.id, a.id);
        assert_eq!(
            (n.mime.as_str(), n.width, n.height),
            ("image/jpeg", 300, 300)
        );
        assert!(store(dir.path(), &conn, b"nada".to_vec(), false).is_err());
    }

    #[test]
    fn finds_cover_in_folder_by_known_names() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(find_in_folder(dir.path()), None);
        std::fs::write(dir.path().join("Folder.JPG"), b"x").unwrap();
        std::fs::write(dir.path().join("notes.png"), b"x").unwrap();
        assert_eq!(
            find_in_folder(dir.path()).unwrap().file_name().unwrap(),
            "Folder.JPG"
        );
        std::fs::write(dir.path().join("cover.png"), b"x").unwrap();
        assert_eq!(
            find_in_folder(dir.path()).unwrap().file_name().unwrap(),
            "cover.png",
            "cover tem preferência"
        );
    }

    #[test]
    fn extraction_reads_embedded_covers_once() {
        use djpro_db::library::{ScannedTrack, ensure_source, upsert_scanned};
        let music = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        // Um WAV com capa e um sem.
        for (name, cover) in [("a.wav", true), ("b.wav", false)] {
            let p = music.path().join(name);
            crate::tags::tests_support::wav(&p);
            if cover {
                djpro_tags::write(
                    &p,
                    &djpro_tags::TagWrite {
                        artwork: img::ArtworkWrite::Set(img::tests_png(40, 40)),
                        ..Default::default()
                    },
                )
                .unwrap();
            }
        }
        let mut conn = djpro_db::open(cache.path()).unwrap();
        let src = ensure_source(&conn, &music.path().to_string_lossy(), 0).unwrap();
        let tx = conn.transaction().unwrap();
        let tracks: Vec<_> = ["a.wav", "b.wav"]
            .iter()
            .map(|n| ScannedTrack {
                rel_path: (*n).into(),
                quick_hash: (*n).into(),
                format: "wav".into(),
                ..Default::default()
            })
            .collect();
        upsert_scanned(&tx, src, &tracks, 0).unwrap();
        tx.commit().unwrap();
        drop(conn);

        let done = extract(cache.path(), &CancelToken::default(), &|_| ()).unwrap();
        assert_eq!((done.checked, done.found), (2, 1));
        let again = extract(cache.path(), &CancelToken::default(), &|_| ()).unwrap();
        assert_eq!(again.checked, 0, "já lidas");

        let conn = djpro_db::open(cache.path()).unwrap();
        let rows = query::tracks_by_ids(&conn, &[TrackId(1), TrackId(2)]).unwrap();
        assert!(rows[0].artwork.is_some() && !rows[0].dirty);
        assert_eq!(rows[1].artwork, None);
    }
}
