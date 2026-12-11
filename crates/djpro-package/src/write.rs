//! Exportar o pacote.

use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

use djpro_core::{
    ids::TrackId,
    jobs::{CancelToken, JobProgress, ProgressSink},
    workspace::WorkspaceConfig,
};
use djpro_db::{manifest, portable_playlists};
use rusqlite::Connection;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{
    AudioFile, Error, FORMAT, HEADER, Header, MANIFEST, PLAYLISTS, Result, SourceInfo, VERSION,
    Variant, WORKSPACE, read::zip_name,
};

/// Buffer da cópia das músicas: leitura sequencial em blocos grandes (bom para HD e pendrive).
const COPY_BUF: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub variant: Variant,
    pub now: i64,
    pub app_version: String,
}

/// Nome da pasta de uma fonte, sem caracteres que o sistema de arquivos recusa.
fn label_of(root: &Path) -> String {
    let n = root.file_name().map_or_else(
        || "Musicas".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    crate::read::clean_component(&n)
}

fn sync_dir(path: &Path) {
    // Melhor esforço: em Windows não dá para abrir uma pasta como arquivo.
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty())
        && let Ok(f) = File::open(dir)
    {
        let _ = f.sync_all();
    }
}

fn part_path(dest: &Path) -> PathBuf {
    let mut n = dest.as_os_str().to_owned();
    n.push(".part");
    PathBuf::from(n)
}

/// Grava o pacote em `dest` (que não pode existir).
///
/// Lê a biblioteca e os arquivos de música, sem alterar nada. Se falhar ou for cancelado, o
/// arquivo parcial é removido.
///
/// # Errors
/// [`Error::Exists`] se `dest` já existe; E/S; banco; [`Error::Canceled`].
pub fn export(
    conn: &Connection,
    config: &WorkspaceConfig,
    dest: &Path,
    opts: &ExportOptions,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
) -> Result<Header> {
    if dest.exists() {
        return Err(Error::Exists(dest.to_path_buf()));
    }
    let tmp = part_path(dest);
    let result = write_all(conn, config, &tmp, opts, cancel, progress);
    match result {
        Ok(h) => {
            std::fs::rename(&tmp, dest).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                Error::io(dest, e)
            })?;
            sync_dir(dest);
            Ok(h)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn json_err(e: &serde_json::Error) -> Error {
    Error::Corrupt(e.to_string())
}

#[allow(clippy::too_many_lines)]
fn write_all(
    conn: &Connection,
    config: &WorkspaceConfig,
    tmp: &Path,
    opts: &ExportOptions,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
) -> Result<Header> {
    let (mani, report, ids) =
        manifest::export_with_ids(conn, opts.now, opts.variant == Variant::Full)?;
    let entry_of: HashMap<TrackId, usize> = ids.iter().copied().zip(0..).collect();
    let playlists = portable_playlists::export(conn, &entry_of)?;

    // De onde vem cada faixa: pasta de origem (rótulo único) e caminho relativo.
    let rows = djpro_db::export::tracks(conn, Some(&ids))?;
    let mut labels: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut source_of: HashMap<TrackId, (String, String, PathBuf, u64)> = HashMap::new();
    for r in rows {
        let depth = r.rel_path.split('/').count();
        let root = r
            .path
            .ancestors()
            .nth(depth)
            .unwrap_or(Path::new(""))
            .to_path_buf();
        let taken: Vec<String> = labels.values().cloned().collect();
        let label = labels
            .entry(root.clone())
            .or_insert_with(|| {
                let base = label_of(&root);
                let mut name = base.clone();
                let mut n = 2;
                while taken.contains(&name) {
                    name = format!("{base} ({n})");
                    n += 1;
                }
                name
            })
            .clone();
        source_of.insert(
            r.id,
            (
                label,
                r.rel_path,
                r.path,
                u64::try_from(r.file_size).unwrap_or(0),
            ),
        );
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for i in &ids {
        if let Some((l, ..)) = source_of.get(i) {
            *counts.entry(l.clone()).or_default() += 1;
        }
    }

    let file = File::create(tmp).map_err(|e| Error::io(tmp, e))?;
    let mut zip = ZipWriter::new(BufWriter::with_capacity(COPY_BUF, file));
    let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(true);

    // Configuração sem os caminhos deste computador: as pastas são escolhidas na importação.
    let mut cfg = config.clone();
    cfg.sources.clear();
    let toml_text = toml::to_string_pretty(&cfg).map_err(|e| Error::Corrupt(e.to_string()))?;
    let put = |zip: &mut ZipWriter<BufWriter<File>>, name: &str, bytes: &[u8]| -> Result<()> {
        zip.start_file(name, deflate)?;
        zip.write_all(bytes).map_err(|e| Error::io(tmp, e))
    };
    put(&mut zip, MANIFEST, manifest::to_json(&mani)?.as_bytes())?;
    put(
        &mut zip,
        PLAYLISTS,
        &serde_json::to_vec(&playlists).map_err(|e| json_err(&e))?,
    )?;
    put(&mut zip, WORKSPACE, toml_text.as_bytes())?;

    let mut audio: Vec<AudioFile> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    if opts.variant == Variant::Full {
        // Ordem de caminho: no HD e no pendrive, pastas vizinhas ficam perto no disco.
        let mut order: Vec<usize> = (0..ids.len()).collect();
        order.sort_by(|a, b| {
            let (x, y) = (&source_of[&ids[*a]], &source_of[&ids[*b]]);
            (&x.0, &x.1).cmp(&(&y.0, &y.1))
        });
        let total = order.len() as u64;
        for (n, i) in order.into_iter().enumerate() {
            if cancel.is_canceled() {
                return Err(Error::Canceled);
            }
            progress.report(JobProgress {
                done: n as u64,
                total: Some(total),
                stage_key: "package-stage-audio".into(),
            });
            let (label, rel, path, _) = &source_of[&ids[i]];
            let Ok(f) = File::open(path) else {
                failed.push(rel.clone());
                continue;
            };
            zip.start_file(zip_name(i, rel), stored)?;
            let size = std::io::copy(&mut BufReader::with_capacity(COPY_BUF, f), &mut zip)
                .map_err(|e| Error::io(path, e))?;
            audio.push(AudioFile {
                entry: i,
                source: label.clone(),
                rel_path: rel.clone(),
                size,
            });
        }
    }

    let header = Header {
        format: FORMAT.into(),
        version: VERSION,
        created_at: opts.now,
        app_version: opts.app_version.clone(),
        variant: opts.variant,
        workspace_name: config.workspace.name.clone(),
        tracks: mani.tracks.len(),
        without_signature: report.without_signature,
        playlists: playlists.len(),
        sources: counts
            .into_iter()
            .map(|(name, tracks)| SourceInfo { name, tracks })
            .collect(),
        audio,
        audio_failed: failed,
    };
    put(
        &mut zip,
        HEADER,
        &serde_json::to_vec(&header).map_err(|e| json_err(&e))?,
    )?;
    let mut out = zip.finish()?;
    out.flush().map_err(|e| Error::io(tmp, e))?;
    out.into_inner()
        .map_err(|e| Error::io(tmp, e.into_error()))?
        .sync_all()
        .map_err(|e| Error::io(tmp, e))?;
    Ok(header)
}
