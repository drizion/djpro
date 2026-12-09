//! Escaneamento da biblioteca (spec §7.1–7.3).
//!
//! Fluxo por pasta de origem:
//! 1. **Descoberta**: percorre a pasta (e subpastas), filtra por extensão e exclusões.
//! 2. **Triagem incremental**: arquivos com mesmo tamanho e data de modificação já indexados
//!    são pulados (spec §7.2).
//! 3. **Leitura**: em paralelo, calcula o hash rápido e lê tags/propriedades.
//! 4. **Gravação**: em lotes, numa transação por lote.
//! 5. **Ausentes**: o que estava no banco e não apareceu vira `missing` (nunca é apagado).
//!
//! Cancelável entre lotes; o que já foi gravado permanece válido.

mod hash;
pub use hash::{full_hash, hash_bytes};
pub mod relocate;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::{Instant, UNIX_EPOCH},
};

use djpro_core::{
    jobs::{CancelToken, JobProgress, ProgressSink},
    model::AudioFormat,
    workspace::{SourceConfig, Workspace},
};
use djpro_db::library::{self, ScannedTrack};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use rusqlite::Connection;
use serde::Serialize;

pub use hash::quick_hash;

/// Quantos arquivos são lidos e gravados por transação.
const BATCH: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] djpro_db::Error),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("padrão de exclusão inválido {pattern:?}: {source}")]
    Glob {
        pattern: String,
        source: globset::Error,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Resumo de um escaneamento.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ScanReport {
    /// Arquivos de áudio encontrados nas pastas.
    pub found: u64,
    pub new_or_changed: u64,
    pub unchanged: u64,
    pub missing: u64,
    /// Arquivos movidos dentro das pastas da biblioteca, religados sozinhos (spec §7.8).
    pub relocated: u64,
    pub unreadable: u64,
    /// Pastas de origem que não existem no disco (precisam ser reconectadas, spec §5.3).
    pub unreachable_sources: Vec<PathBuf>,
    pub canceled: bool,
    pub elapsed_ms: u64,
}

/// Etapas reportadas no progresso (chaves i18n).
pub mod stage {
    pub const DISCOVER: &str = "scan-stage-discover";
    pub const READ: &str = "scan-stage-read";
    pub const DONE: &str = "scan-stage-done";
}

/// Escaneia todas as pastas da área de trabalho.
pub fn scan_workspace(
    ws: &Workspace,
    conn: &mut Connection,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<ScanReport> {
    let started = Instant::now();
    let last_id_before = djpro_db::relocate::last_track_id(conn)?;
    let mut report = ScanReport::default();
    for source in &ws.config.sources {
        let root = ws.resolve_source(source);
        if !root.is_dir() {
            tracing::warn!(root = %root.display(), "pasta de origem inacessível");
            report.unreachable_sources.push(root);
            continue;
        }
        scan_source(&root, source, conn, sink, cancel, &mut report)?;
        if report.canceled {
            break;
        }
    }
    if !report.canceled {
        report.relocated =
            relocate::auto_relocate(conn, last_id_before, jiff::Timestamp::now().as_second())?
                as u64;
    }
    report.elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    sink.report(JobProgress {
        done: report.found,
        total: Some(report.found),
        stage_key: stage::DONE.into(),
    });
    tracing::info!(?report, "escaneamento concluído");
    Ok(report)
}

/// Arquivo candidato encontrado na descoberta.
#[derive(Debug)]
struct Candidate {
    abs: PathBuf,
    rel: String,
    size: i64,
    mtime: i64,
    format: AudioFormat,
}

fn scan_source(
    root: &Path,
    source: &SourceConfig,
    conn: &mut Connection,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
    report: &mut ScanReport,
) -> Result<()> {
    let now = jiff::Timestamp::now().as_second();
    let source_id = library::ensure_source(conn, &normalize(root), now)?;
    let known = library::known_files(conn, source_id)?;

    let candidates = discover(root, source, sink, cancel, report)?;
    if report.canceled {
        return Ok(());
    }

    let mut seen: HashSet<&str> = HashSet::with_capacity(candidates.len());
    let mut todo: Vec<&Candidate> = Vec::new();
    for c in &candidates {
        seen.insert(c.rel.as_str());
        match known.get(&c.rel) {
            Some(k) if k.size == c.size && k.mtime == c.mtime => report.unchanged += 1,
            _ => todo.push(c),
        }
    }

    let total = report.found;
    let mut done = report.unchanged;
    for chunk in todo.chunks(BATCH) {
        if cancel.is_canceled() {
            report.canceled = true;
            return Ok(());
        }
        let scanned: Vec<ScannedTrack> = chunk.par_iter().map(|c| read_candidate(c)).collect();
        report.unreadable += scanned.iter().filter(|t| t.corrupt).count() as u64;
        let tx = conn.transaction()?;
        library::upsert_scanned(&tx, source_id, &scanned, now)?;
        tx.commit()?;
        report.new_or_changed += chunk.len() as u64;
        done += chunk.len() as u64;
        sink.report(JobProgress {
            done,
            total: Some(total),
            stage_key: stage::READ.into(),
        });
    }

    let gone: Vec<_> = known
        .iter()
        .filter(|(rel, _)| !seen.contains(rel.as_str()))
        .map(|(_, k)| k.id)
        .collect();
    if !gone.is_empty() {
        let tx = conn.transaction()?;
        report.missing += library::mark_missing(&tx, &gone, now)? as u64;
        tx.commit()?;
    }
    Ok(())
}

fn discover(
    root: &Path,
    source: &SourceConfig,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
    report: &mut ScanReport,
) -> Result<Vec<Candidate>> {
    let excludes = build_globset(&source.exclude_globs)?;
    let walker = walkdir::WalkDir::new(root)
        .follow_links(false)
        .max_depth(if source.recursive { usize::MAX } else { 1 });
    let mut out = Vec::new();
    for entry in walker.into_iter().filter_map(|e| match e {
        Ok(e) => Some(e),
        Err(err) => {
            tracing::debug!(%err, "entrada ignorada");
            None
        }
    }) {
        if !entry.file_type().is_file() {
            continue;
        }
        let Some(format) = entry
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .and_then(AudioFormat::from_extension)
        else {
            continue;
        };
        if !source.include.contains(&format) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        let rel = normalize(rel);
        if excludes.is_match(&rel) || is_hidden(&rel) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        out.push(Candidate {
            abs: entry.path().to_path_buf(),
            rel,
            size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
            mtime: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0)),
            format,
        });
        report.found += 1;
        if report.found.is_multiple_of(250) {
            if cancel.is_canceled() {
                report.canceled = true;
                break;
            }
            sink.report(JobProgress {
                done: report.found,
                total: None,
                stage_key: stage::DISCOVER.into(),
            });
        }
    }
    Ok(out)
}

/// Prévia rápida de uma pasta antes do escaneamento completo (spec §6.3):
/// só conta arquivos de áudio e soma tamanhos, sem ler tags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct FolderPreview {
    pub audio_files: u64,
    pub bytes: u64,
}

pub fn preview_folder(root: &Path, recursive: bool) -> FolderPreview {
    let mut p = FolderPreview::default();
    let walker = walkdir::WalkDir::new(root).max_depth(if recursive { usize::MAX } else { 1 });
    for e in walker.into_iter().filter_map(std::result::Result::ok) {
        let is_audio = e.file_type().is_file()
            && e.path()
                .extension()
                .and_then(|x| x.to_str())
                .and_then(AudioFormat::from_extension)
                .is_some();
        if is_audio {
            p.audio_files += 1;
            p.bytes += e.metadata().map_or(0, |m| m.len());
        }
    }
    p
}

/// Lê um arquivo que o app acabou de criar (ex.: um MP3 convertido) como se o escaneamento o
/// tivesse encontrado dentro de `root`. `None` se não for um formato de áudio conhecido.
pub fn scan_file(root: &Path, abs: &Path) -> Option<ScannedTrack> {
    let format = abs
        .extension()
        .and_then(|x| x.to_str())
        .and_then(AudioFormat::from_extension)?;
    let meta = std::fs::metadata(abs).ok()?;
    let rel = normalize(abs.strip_prefix(root).ok()?);
    Some(read_candidate(&Candidate {
        abs: abs.to_path_buf(),
        rel,
        size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
        mtime: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0)),
        format,
    }))
}

fn read_candidate(c: &Candidate) -> ScannedTrack {
    let mut t = ScannedTrack {
        rel_path: c.rel.clone(),
        file_size: c.size,
        mtime: c.mtime,
        format: c.format.extension().to_owned(),
        ..Default::default()
    };
    match quick_hash(&c.abs) {
        Ok(h) => t.quick_hash = h,
        Err(e) => {
            tracing::warn!(file = %c.abs.display(), error = %e, "falha no hash");
            t.corrupt = true;
            return t;
        }
    }
    match djpro_tags::read(&c.abs) {
        Ok(info) => {
            t.duration_ms = i64::try_from(info.props.duration_ms).ok();
            t.bitrate = info.props.bitrate;
            t.sample_rate = info.props.sample_rate;
            t.bit_depth = info.props.bit_depth;
            t.channels = info.props.channels;
            t.title = info.tags.title;
            t.artist = info.tags.artist;
            t.album = info.tags.album;
            t.genre = info.tags.genre;
            t.comment = info.tags.comment;
            t.year = info.tags.year;
            t.bpm = info.tags.bpm;
            t.key = info.tags.key;
            t.version = info.tags.version;
            t.rating = info.tags.rating.unwrap_or(0);
        }
        Err(e) => {
            // Arquivo vazio/corrompido é problema do arquivo, não do app: fica marcado como `corrupt`
            // e a UI mostra; não vai ao Sentry (RUST-F/J/9).
            tracing::info!(error = %e, "arquivo ilegível");
            t.corrupt = true;
        }
    }
    t
}

fn build_globset(patterns: &[String]) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        let g = Glob::new(p).map_err(|source| Error::Glob {
            pattern: p.clone(),
            source,
        })?;
        b.add(g);
    }
    b.build().map_err(|source| Error::Glob {
        pattern: patterns.join(", "),
        source,
    })
}

/// Caminho com `/` em qualquer SO (o banco é portátil entre sistemas).
fn normalize(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Ignora arquivos e pastas ocultos (`.Trash`, `._arquivo` do macOS etc.).
fn is_hidden(rel: &str) -> bool {
    rel.split('/').any(|part| part.starts_with('.'))
}

#[cfg(test)]
mod tests;
