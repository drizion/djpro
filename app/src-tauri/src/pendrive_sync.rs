//! Aplicar no Pendrive DJPro (spec §14.2.8, experimental): prévia, aplicação, desfazer e backups.
//!
//! Fluxo, sempre nesta ordem:
//! 1. `pendrive_plan_start` monta o que o pendrive deve conter a partir do catálogo (áudios,
//!    análises, `export.pdb` e `exportLibrary.db`), compara com o que já está lá e **só guarda a
//!    prévia na memória**. Nada é gravado no pendrive;
//! 2. o DJ vê a prévia e confirma; `pendrive_apply_start` aplica essa prévia com backup
//!    automático (a guarda desfaz sozinha se algo falhar);
//! 3. `pendrive_restore` desfaz uma aplicação a partir do backup dela.
//!
//! Os backups ficam na pasta de dados do app, nunca no pendrive. A impressão digital do pendrive
//! depois de cada gravação é guardada em `pendrive-estado.json`: se alguém mexer no pendrive fora
//! do DJPro, a próxima prévia é recusada em vez de passar por cima.

#![allow(clippy::needless_pass_by_value)]

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use djpro_analysis::bpm::{self, BpmConfig};
use djpro_core::{
    jobs::{CancelToken, JobProgress},
    keys::Camelot,
};
use djpro_db::{cues as db_cues, export, manual_playlists};
use djpro_pendrive::{
    anlz::BeatGrid,
    compose::{
        AudioCopy, ComposeInput, ComposeTrack, ComposedFile, LimitCopy, LimitKind, RenamedAudio,
        compose,
    },
    cues::Cue as PdCue,
    model::{ExportPlaylist, ExportTrack, KEYS},
    mp3,
    playlists::{self, FolderTrack, ManualItem},
    props::{self, TrackAudio},
    waveform::WaveformBuilder,
};
use djpro_pendrive_guard::{
    PendriveKey, key, open,
    sync::{
        ApplyOptions, Desired, DesiredCopy, DesiredFile, Plan, PlanError, Progress,
        apply_with_progress, backup, foreign_audio, manifest, plan::ChangeKind, restore, trash,
    },
};
use rayon::prelude::*;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    error::{IpcError, IpcResult},
    pendrive::{config_dir, find_removable, require},
    pendrive_cache::{self as pd_cache, Cached},
    pendrive_compat::{self as compat, CompatReport, TrackSpec},
    pendrive_known as pd_known,
    state::{AppState, guard},
    workers::worker_count,
};

/// Quantas linhas da prévia vão para a tela (o resto vira "+ N outras").
const SAMPLE_ROWS: usize = 200;
/// Playlist com todas as faixas; as demais espelham as pastas da biblioteca.
const ALL_PLAYLIST: &str = "DJPro";

/// Prévia pronta, esperando a confirmação do DJ.
#[derive(Debug)]
pub(crate) struct PendingPlan {
    mount: String,
    plan: Plan,
    /// Faixas da biblioteca que entram no pendrive (para o registro de pendrives conhecidos).
    tracks: usize,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PlanRow {
    /// `new`, `updated`, `trash` ou `conflict` (áudio novo que mudou de nome).
    kind: &'static str,
    path: String,
    size: u64,
    /// Em `conflict`: o caminho que a faixa teria, já ocupado por um arquivo que não é do DJPro.
    wanted: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PlanSummary {
    mount: String,
    added: usize,
    replaced: usize,
    trash: usize,
    /// Áudios novos que ganharam o sufixo (2) por já haver um arquivo do DJ com o nome deles.
    conflicts: usize,
    unchanged: usize,
    /// Faixas do catálogo que não puderam ser lidas e ficaram de fora.
    skipped: usize,
    /// Faixas cuja análise veio do cache (não precisaram ser decodificadas de novo).
    reused: usize,
    /// Músicas que já estavam no pendrive: os bancos apontam para onde estão, sem cópia.
    in_place: usize,
    /// Músicas que já estavam no pendrive mas passam de 8 níveis de pasta e vão para `Contents/`.
    limit_depth: usize,
    /// Músicas que já estavam no pendrive em pasta com mais de 10.000 itens e vão para `Contents/`.
    limit_items: usize,
    bytes: u64,
    free: u64,
    fits: bool,
    /// Há backups além dos 10 que se guardam.
    backups: usize,
    /// O pendrive mudou fora do DJPro desde a última vez (ex.: Rekordbox). Só aviso.
    external_changes: bool,
    /// Tabela de partição do pendrive (`mbr`, `gpt` ou `unknown`); `gpt` vira aviso na prévia.
    partition: &'static str,
    rows: Vec<PlanRow>,
    /// Linhas além das mostradas.
    more: usize,
    /// Uma entrada por aparelho da tabela: faixas e sistema de arquivos que não servem a ele.
    compat: Vec<CompatReport>,
    /// Sistema de arquivos do pendrive (`fat32`, `exfat`…), para o aviso da prévia.
    filesystem: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PlanFailed {
    code: &'static str,
    detail: String,
    /// Caminhos em conflito ou grandes demais, quando for o caso.
    items: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Applied {
    added: usize,
    replaced: usize,
    trashed: usize,
    bytes: u64,
    stamp: String,
    seconds: u64,
}

#[derive(Debug, Serialize)]
pub(crate) struct BackupDto {
    stamp: String,
    bytes: u64,
    items: usize,
    /// Passou dos 10 mais recentes: só sai com a confirmação do DJ.
    excess: bool,
}

fn backup_root(app: &AppHandle) -> Result<PathBuf, IpcError> {
    Ok(config_dir(app)?.join("pendrive-backups"))
}

fn state_file(app: &AppHandle) -> Result<PathBuf, IpcError> {
    Ok(config_dir(app)?.join("pendrive-estado.json"))
}

fn read_fingerprints(app: &AppHandle) -> BTreeMap<String, String> {
    state_file(app)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn remember_fingerprint(app: &AppHandle, id: &str, fingerprint: &str) {
    let mut all = read_fingerprints(app);
    all.insert(id.to_owned(), fingerprint.to_owned());
    let Ok(path) = state_file(app) else { return };
    if let Ok(json) = serde_json::to_string(&all)
        && let Err(e) = fs::write(path, json)
    {
        tracing::warn!(error = %e, "não foi possível guardar o estado do pendrive");
    }
}

fn failed(code: &'static str, detail: &str, items: Vec<String>) -> PlanFailed {
    PlanFailed {
        code,
        detail: detail.to_owned(),
        items,
    }
}

impl From<IpcError> for PlanFailed {
    fn from(e: IpcError) -> Self {
        failed(e.code, &e.detail, Vec::new())
    }
}

fn plan_failed(e: &PlanError) -> PlanFailed {
    let items = match e {
        PlanError::Conflicts(v) | PlanError::TooLarge(v) => v.clone(),
        _ => Vec::new(),
    };
    tracing::warn!(error = %e, "prévia do pendrive recusada");
    failed(e.code(), &e.to_string(), items)
}

fn day(secs: i64) -> String {
    jiff::Timestamp::from_second(secs)
        .map(|t| t.to_string().chars().take(10).collect())
        .unwrap_or_default()
}

fn slot_of(c: &db_cues::Cue) -> Option<u8> {
    // Hot cue e hot loop têm letra (A = 1); cue e loop de memória não têm: slot 0.
    match c.slot.as_deref().and_then(|s| s.bytes().next()) {
        Some(b) => Some(b.saturating_sub(b'A').min(15) + 1),
        None if c.kind == "memory" || c.kind == "loop" => Some(0),
        None => None,
    }
}

fn to_pd_cues(cues: &[db_cues::Cue]) -> Vec<PdCue> {
    cues.iter()
        .filter(|c| c.state == "active")
        .filter_map(|c| {
            let start = u32::try_from(c.position_ms.max(0)).ok()?;
            Some(PdCue {
                slot: slot_of(c)?,
                start_ms: start,
                end_ms: c
                    .length_ms
                    .and_then(|l| u32::try_from(c.position_ms.max(0) + l).ok()),
                comment: c.label.clone().unwrap_or_default(),
                ..PdCue::default()
            })
        })
        .collect()
}

/// Decodifica a faixa uma vez: ondas, duração e (se `need_bpm`) o andamento. É a parte cara.
fn analyze_audio(row: &export::ExportRow, need_bpm: bool) -> Option<Cached> {
    let mut builder: Option<WaveformBuilder> = None;
    let mut mono: Vec<f32> = Vec::new();
    let mut frames: u64 = 0;
    let mut rate = 0;
    let decoded = djpro_audio::decode_interleaved(&row.path, |block, channels, sample_rate| {
        rate = sample_rate;
        if builder.is_none() {
            builder = WaveformBuilder::new(sample_rate).ok();
        }
        if let Some(b) = builder.as_mut() {
            b.push_interleaved(block, channels);
        }
        frames += (block.len() / channels.max(1)) as u64;
        if need_bpm {
            #[allow(clippy::cast_precision_loss)]
            mono.extend(
                block
                    .chunks(channels.max(1))
                    .map(|f| f.iter().sum::<f32>() / channels as f32),
            );
        }
    });
    if decoded.is_err() || rate == 0 {
        tracing::warn!(path = %row.path.display(), "faixa ilegível: fica fora do pendrive");
        return None;
    }
    let waveforms = builder?.finish().ok()?;
    let duration_ms = u32::try_from(frames * 1000 / u64::from(rate)).unwrap_or(u32::MAX);
    let bpm = if need_bpm {
        match bpm::analyze(&mono, rate, &BpmConfig::default()) {
            Ok(a) => Some((a.bpm, a.first_beat_ms)),
            // O catálogo já tem BPM: só faltava a primeira batida. Sem ela a faixa ainda sai (a
            // grade usa o ponto zero e a prévia a conta como "grade não confiável").
            Err(_) if row.bpm.is_some() => None,
            Err(_) => return None,
        }
    } else {
        None
    };
    let bytes = fs::read(&row.path).ok()?;
    Some(Cached {
        waveforms,
        duration_ms,
        sample_rate: rate,
        bpm,
        mp3_samples: mp3::scan(&bytes).map(|i| i.total_samples()),
    })
}

/// Análise da faixa, do cache quando o arquivo não mudou. Devolve também se veio do cache.
fn analysis_for(row: &export::ExportRow, cache_dir: Option<&Path>) -> Option<(Cached, u64, bool)> {
    // Também detecta quando o BPM veio da tag ou de edição e não há primeira batida salva: sem
    // ela a grade começaria em 0 ms, fora do tempo do áudio.
    let need_bpm = row.bpm.is_none() || row.first_beat_ms.is_none();
    let slot = cache_dir.and_then(|d| pd_cache::path_for(d, row.id.0, &row.path));
    if let Some((file, len)) = &slot
        && let Some(hit) = pd_cache::load(file)
        // Sem BPM ou sem primeira batida no catálogo, um cache sem andamento não serve.
        && (!need_bpm || hit.bpm.is_some())
    {
        return Some((hit, *len, true));
    }
    let fresh = analyze_audio(row, need_bpm)?;
    let len = match &slot {
        Some((file, len)) => {
            pd_cache::store(file, &fresh);
            *len
        }
        None => fs::metadata(&row.path).ok()?.len(),
    };
    Some((fresh, len, false))
}

/// Nome do tom como o Rekordbox grava (`Am`, `Db`, `Abm`), a partir de Camelot (`8A`) ou do nome
/// musical. `None` se não reconhece (a coluna fica vazia no aparelho).
fn rekordbox_key(raw: &str) -> Option<&'static str> {
    let name = Camelot::parse(raw)?.musical();
    // O DJPro escreve C#m e G#m; o Rekordbox usa Dbm e Abm nos tons menores.
    let name = match name.as_str() {
        "C#m" => "Dbm",
        "G#m" => "Abm",
        other => other,
    };
    KEYS.iter().find(|(k, _)| *k == name).map(|(k, _)| *k)
}

/// BPM e primeira batida da grade. O BPM do catálogo vale; a primeira batida é a salva, ou a
/// que a detecção achou. Só cai em 0 ms se nenhuma existir (a análise não conseguiu detectar).
fn grid_start(
    catalog_bpm: Option<f64>,
    catalog_first_beat: Option<f64>,
    detected: Option<(f64, f64)>,
) -> Option<(f64, f64)> {
    match (catalog_bpm, detected) {
        (Some(b), found) => {
            let first = catalog_first_beat.or(found.map(|(_, f)| f)).unwrap_or(0.0);
            Some((b, first))
        }
        (None, found) => found,
    }
}

/// Dados de áudio para profundidade e bitrate. Faixa sem perda e sem profundidade no
/// catálogo (varrida antes de o DJPro guardá-la) tem o cabeçalho relido, que é barato.
fn audio_props(row: &export::ExportRow, rate: u32, len: u64, duration_ms: u32) -> TrackAudio<'_> {
    let (mut depth, mut channels) = (row.bit_depth, row.channels);
    if props::is_lossless(&row.format)
        && (depth.is_none() || channels.is_none())
        && let Ok(info) = djpro_tags::read(&row.path)
    {
        depth = depth.or(info.props.bit_depth);
        channels = channels.or(info.props.channels);
    }
    TrackAudio {
        format: &row.format,
        bitrate: row.bitrate,
        sample_rate: Some(rate),
        bit_depth: depth,
        channels,
        file_size: len,
        duration_ms: u64::from(duration_ms),
    }
}

fn build_track(
    row: &export::ExportRow,
    id: u32,
    cues: &[db_cues::Cue],
    cache_dir: Option<&Path>,
) -> Option<(ComposeTrack, bool)> {
    let (a, len, cached) = analysis_for(row, cache_dir)?;
    let (bpm_value, first_beat) = grid_start(row.bpm, row.first_beat_ms, a.bpm)?;
    let (duration_ms, rate) = (a.duration_ms, a.sample_rate);
    let key = row
        .key
        .as_deref()
        .and_then(rekordbox_key)
        .map(str::to_owned);
    let audio = audio_props(row, rate, len, duration_ms);
    let track = ComposeTrack {
        meta: ExportTrack {
            id,
            title: row.title.clone().unwrap_or_default(),
            artist: row.artist.clone().unwrap_or_default(),
            album: row.album.clone().unwrap_or_default(),
            genre: row.genre.clone().unwrap_or_default(),
            comment: row.comment.clone().unwrap_or_default(),
            mix_name: row.version.clone().unwrap_or_default(),
            key,
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            tempo_x100: (bpm_value * 100.0).round() as u32,
            duration_secs: u16::try_from(duration_ms / 1000).unwrap_or(u16::MAX),
            year: row.year.and_then(|y| u16::try_from(y).ok()).unwrap_or(0),
            bitrate: props::bitrate_kbps(&audio),
            sample_rate: rate,
            sample_depth: props::sample_depth(&audio),
            file_size: u32::try_from(len).unwrap_or(u32::MAX),
            rating: row.rating.min(5),
            date_added: day(row.created_at),
            cues: to_pd_cues(cues),
            ..ExportTrack::default()
        },
        // Canônico, para comparar com a raiz do pendrive (links e `..` não enganam a checagem).
        source: std::fs::canonicalize(&row.path).unwrap_or_else(|_| row.path.clone()),
        grid: BeatGrid::constant(bpm_value, first_beat, duration_ms),
        waveforms: a.waveforms,
        mp3_samples: a.mp3_samples,
    };
    Some((track, cached))
}

/// Nome curto do sistema de arquivos para a tela.
fn fs_name(fs: &djpro_pendrive_guard::filesystem::FileSystem) -> String {
    use djpro_pendrive_guard::filesystem::FileSystem as F;
    match fs {
        F::Fat32 => "fat32".into(),
        F::ExFat => "exfat".into(),
        F::Other(n) => n.to_ascii_lowercase(),
    }
}

fn master_db_id(pendrive_id: &str) -> u32 {
    let hash = blake3::hash(pendrive_id.as_bytes());
    let b = hash.as_bytes();
    (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) & 0x7fff_ffff) | 1
}

fn emit_progress(app: &AppHandle, done: usize, total: usize) {
    let _ = app.emit(
        "pendrive://progress",
        JobProgress {
            done: done as u64,
            total: Some(total as u64),
            stage_key: "job-pendrive-plan".into(),
        },
    );
}

/// Andamento de uma etapa da aplicação (`pendrive://apply-progress`).
#[derive(Debug, Clone, Serialize)]
struct ApplyProgress {
    /// `backup`, `trash`, `audio`, `analysis`, `library` ou `verify`.
    phase: &'static str,
    done: usize,
    total: usize,
    bytes_done: u64,
    bytes_total: u64,
}

fn emit_apply_progress(app: &AppHandle, p: Progress) {
    let _ = app.emit(
        "pendrive://apply-progress",
        ApplyProgress {
            phase: p.phase.code(),
            done: p.done,
            total: p.total,
            bytes_done: p.bytes_done,
            bytes_total: p.bytes_total,
        },
    );
}

/// Contagens e linhas da prévia (as `SAMPLE_ROWS` primeiras).
fn rows_of(plan: &Plan, renamed: &[RenamedAudio]) -> RowsOf {
    let (mut added, mut replaced) = (0, 0);
    let mut conflict_rows = Vec::new();
    let mut all_rows = Vec::new();
    for c in &plan.changes {
        let renamed_from = renamed.iter().find(|r| r.actual == c.path);
        let kind = match c.kind {
            ChangeKind::Add => {
                added += 1;
                if renamed_from.is_some() {
                    "conflict"
                } else {
                    "new"
                }
            }
            ChangeKind::Replace => {
                replaced += 1;
                "updated"
            }
        };
        let row = PlanRow {
            kind,
            path: c.path.clone(),
            size: c.size,
            wanted: renamed_from.map(|r| r.wanted.clone()),
        };
        if kind == "conflict" {
            conflict_rows.push(row);
        } else {
            all_rows.push(row);
        }
    }
    for p in &plan.trash {
        all_rows.push(PlanRow {
            kind: "trash",
            path: p.clone(),
            size: 0,
            wanted: None,
        });
    }
    let conflicts = conflict_rows.len();
    // Conflitos primeiro: são o que o DJ mais precisa ver.
    conflict_rows.append(&mut all_rows);
    let mut all_rows = conflict_rows;
    let more = all_rows.len().saturating_sub(SAMPLE_ROWS);
    all_rows.truncate(SAMPLE_ROWS);
    RowsOf {
        added,
        replaced,
        conflicts,
        rows: all_rows,
        more,
    }
}

/// Contagens e linhas da prévia.
struct RowsOf {
    added: usize,
    replaced: usize,
    conflicts: usize,
    rows: Vec<PlanRow>,
    more: usize,
}

/// Analisa todas as faixas do catálogo (usando o cache). `None` se o DJ cancelou.
/// Devolve as faixas, quantas ficaram de fora e quantas vieram do cache.
/// Faixas prontas para o pendrive e o que ficou de fora.
struct Collected {
    tracks: Vec<ComposeTrack>,
    /// Caminho relativo à fonte de cada faixa de `tracks` (mesma ordem), para as playlists.
    rels: Vec<String>,
    /// Id no banco de cada faixa de `tracks` (mesma ordem), para ligar as playlists manuais.
    db_ids: Vec<i64>,
    /// Formato, taxa e profundidade de cada faixa de `tracks` (mesma ordem), para o perfil de aparelho.
    specs: Vec<TrackSpec>,
    skipped: usize,
    reused: usize,
}

fn collect_tracks(app: &AppHandle, cancel: &CancelToken) -> Result<Option<Collected>, IpcError> {
    let state = app.state::<AppState>();
    let rows = state.with_db(|c| export::tracks(c, None))?;
    let total = rows.len();
    // Recusa antes da parte pesada (ler e analisar faixas): catálogo grande demais para o export.pdb.
    if let Err(e) = djpro_pendrive::track_limit::check(total) {
        tracing::warn!(error = %e, "prévia do pendrive recusada: faixas demais");
        return Err(IpcError::new(e.code(), &e.to_string()));
    }
    let cache_dir = guard(&state.workspace)
        .as_ref()
        .map(|w| w.cache_dir().join("pendrive-analise"));
    // O banco é uma conexão só: lê as marcações antes, em série; o trabalho pesado vai em paralelo.
    let cues: Vec<Vec<db_cues::Cue>> = rows
        .iter()
        .map(|row| {
            state
                .with_db(|c| db_cues::list(c, row.id))
                .unwrap_or_default()
        })
        .collect();
    // Pool próprio e limitado: não disputa com o pool global nem satura a máquina.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(worker_count())
        .thread_name(|i| format!("pendrive-analise-{i}"))
        .build()
        .map_err(|e| IpcError::internal(&e.to_string()))?;
    let done = AtomicUsize::new(0);
    // `collect` em iterador indexado mantém a ordem do catálogo.
    let built: Vec<Option<(ComposeTrack, bool)>> = pool.install(|| {
        rows.par_iter()
            .zip(cues.par_iter())
            .enumerate()
            .map(|(n, (row, cues))| {
                if cancel.is_canceled() {
                    return None;
                }
                let id = u32::try_from(n + 1).unwrap_or(u32::MAX);
                let out = build_track(row, id, cues, cache_dir.as_deref());
                emit_progress(app, done.fetch_add(1, Ordering::Relaxed) + 1, total);
                out
            })
            .collect()
    });
    if cancel.is_canceled() {
        return Ok(None);
    }
    let mut tracks = Vec::with_capacity(total);
    let mut rels = Vec::with_capacity(total);
    let mut db_ids = Vec::with_capacity(total);
    let mut specs = Vec::with_capacity(total);
    let (mut skipped, mut reused) = (0, 0);
    for (row, item) in rows.iter().zip(built) {
        match item {
            Some((t, cached)) => {
                reused += usize::from(cached);
                tracks.push(t);
                rels.push(row.rel_path.clone());
                db_ids.push(row.id.0);
                specs.push(TrackSpec {
                    rel_path: row.rel_path.clone(),
                    format: row.format.clone(),
                    sample_rate: row.sample_rate,
                    bit_depth: row.bit_depth,
                });
            }
            None => skipped += 1,
        }
    }
    Ok(Some(Collected {
        tracks,
        rels,
        db_ids,
        specs,
        skipped,
        reused,
    }))
}

/// Playlists e pastas que o DJ criou no DJPro, com as faixas trocadas pelos ids do pendrive.
/// Faixas que ficaram de fora da exportação (ilegíveis, por exemplo) somem da playlist.
fn manual_items(
    app: &AppHandle,
    tracks: &[ComposeTrack],
    db_ids: &[i64],
) -> Result<Vec<ManualItem>, IpcError> {
    let export_id: HashMap<i64, u32> = db_ids
        .iter()
        .copied()
        .zip(tracks.iter().map(|t| t.meta.id))
        .collect();
    app.state::<AppState>().with_db(|c| {
        manual_playlists::list(c)?
            .into_iter()
            .map(|p| {
                let track_ids = if p.is_folder {
                    Vec::new()
                } else {
                    manual_playlists::track_ids(c, p.id)?
                        .into_iter()
                        .filter_map(|t| export_id.get(&t).copied())
                        .collect()
                };
                Ok(ManualItem {
                    id: p.id,
                    parent_id: p.parent_id,
                    name: p.name,
                    is_folder: p.is_folder,
                    track_ids,
                })
            })
            .collect()
    })
}

/// O que o plano deve deixar no pendrive: arquivos gerados e cópias de áudio.
fn desired_of(files: Vec<ComposedFile>, copies: Vec<AudioCopy>) -> Desired {
    Desired {
        files: files
            .into_iter()
            .map(|f| DesiredFile {
                path: f.path,
                bytes: f.bytes,
            })
            .collect(),
        copies: copies
            .into_iter()
            .map(|c| DesiredCopy {
                from: c.from,
                to: c.to,
            })
            .collect(),
    }
}

/// Quantos itens tem cada pasta (no pendrive) onde há uma música da biblioteca, com a chave
/// `/Pasta/Sub` em minúsculas. Só lista as pastas das músicas que já estão sob `root`; pasta que
/// não dá para ler fica de fora (conta como pequena).
fn folder_item_counts<'a>(
    root: &Path,
    sources: impl Iterator<Item = &'a Path>,
) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for dir in sources.filter_map(Path::parent) {
        let Ok(rel) = dir.strip_prefix(root) else {
            continue;
        };
        let key = rel.components().fold(String::new(), |mut acc, c| {
            acc.push('/');
            acc.push_str(&c.as_os_str().to_string_lossy());
            acc
        });
        let key = key.to_lowercase();
        if key.is_empty() || counts.contains_key(&key) {
            continue;
        }
        if let Ok(read) = fs::read_dir(dir) {
            counts.insert(key, read.count());
        }
    }
    counts
}

/// Playlists do pendrive: uma por pasta da biblioteca mais as manuais do DJ.
fn playlists_of(
    app: &AppHandle,
    tracks: &[ComposeTrack],
    rels: &[String],
    db_ids: &[i64],
) -> Result<Vec<ExportPlaylist>, IpcError> {
    let folder_tracks: Vec<FolderTrack<'_>> = tracks
        .iter()
        .zip(rels)
        .map(|(t, rel_path)| FolderTrack {
            id: t.meta.id,
            rel_path,
        })
        .collect();
    Ok(playlists::with_manual(
        playlists::from_folders(ALL_PLAYLIST, &folder_tracks),
        &manual_items(app, tracks, db_ids)?,
    ))
}

/// Quantos áudios viraram cópia por profundidade e por itens na pasta.
fn limit_counts(copies: &[LimitCopy]) -> (usize, usize) {
    let of = |kind| copies.iter().filter(|l| l.kind == kind).count();
    (of(LimitKind::Depth), of(LimitKind::Items))
}

fn make_plan(
    app: &AppHandle,
    mount: &str,
    cancel: &CancelToken,
) -> Result<Option<(PlanSummary, PendingPlan)>, PlanFailed> {
    let vol = find_removable(mount)?;
    let key: PendriveKey = key::load(&config_dir(app)?)
        .map_err(|e| IpcError::new(e.code(), &e.to_string()))?
        .ok_or_else(|| IpcError::new("pendrive-no-key", "sem chave"))?;
    let marker = open(&vol.root, &key).map_err(|e| IpcError::new(e.code(), &e.to_string()))?;

    let Some(Collected {
        tracks,
        rels,
        db_ids,
        specs,
        skipped,
        reused,
    }) = collect_tracks(app, cancel)?
    else {
        return Ok(None);
    };
    let playlists = playlists_of(app, &tracks, &rels, &db_ids)?;
    // Arquivos do DJ em `Contents/`: nenhum áudio cai em cima deles (sufixo (2)).
    let reserved_paths = foreign_audio(&vol.root, &key).map_err(|e| plan_failed(&e))?;
    let track_count = tracks.len();
    let volume_root = std::fs::canonicalize(&vol.root).ok();
    let folder_items = volume_root
        .as_deref()
        .map(|root| folder_item_counts(root, tracks.iter().map(|t| t.source.as_path())))
        .unwrap_or_default();
    let composed = compose(&ComposeInput {
        device_name: if vol.label.is_empty() {
            "DJPRO".into()
        } else {
            vol.label.clone()
        },
        created_date: marker.created.clone(),
        master_db_id: master_db_id(&marker.id),
        tracks,
        playlists,
        reserved_paths,
        volume_root,
        folder_items,
    })
    .map_err(|e| failed("pendrive-compose", &e.to_string(), Vec::new()))?;
    let (renamed, in_place) = (composed.renamed.clone(), composed.in_place.len());
    let (limit_depth, limit_items) = limit_counts(&composed.limit_copies);

    let desired = desired_of(composed.files, composed.audio_copies);
    let expected = read_fingerprints(app).get(&marker.id).cloned();
    let plan = djpro_pendrive_guard::sync::plan(
        &vol.root,
        &key,
        &vol.filesystem,
        &desired,
        expected.as_deref(),
    )
    .map_err(|e| plan_failed(&e))?;

    let RowsOf {
        added,
        replaced,
        conflicts,
        rows: all_rows,
        more,
    } = rows_of(&plan, &renamed);
    let existing = backup::list(&backup_root(app)?, &marker.id).map_or(0, |l| l.len());
    let summary = PlanSummary {
        mount: mount.to_owned(),
        added,
        replaced,
        trash: plan.trash.len(),
        conflicts,
        unchanged: plan.unchanged,
        skipped,
        reused,
        in_place,
        limit_depth,
        limit_items,
        bytes: plan.bytes_to_write,
        free: vol.free,
        fits: plan.bytes_to_write <= vol.free,
        backups: existing,
        external_changes: plan.external_changes(),
        partition: djpro_pendrive_guard::partition::detect(&vol.root).code(),
        rows: all_rows,
        more,
        compat: compat::evaluate(&specs, compat::fs_of(&vol.filesystem)),
        filesystem: fs_name(&vol.filesystem),
    };
    Ok(Some((
        summary,
        PendingPlan {
            mount: mount.to_owned(),
            plan,
            tracks: track_count,
        },
    )))
}

fn start_job(
    app: &AppHandle,
    state: &State<'_, AppState>,
    name: &str,
    work: impl FnOnce(&AppHandle, &CancelToken) + Send + 'static,
) -> IpcResult<()> {
    let cancel = {
        let mut running = guard(&state.pendrive);
        if running.is_some() {
            return Err(IpcError::scan_running());
        }
        let token = CancelToken::default();
        *running = Some(token.clone());
        token
    };
    let app = app.clone();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            work(&app, &cancel);
            *guard(&app.state::<AppState>().pendrive) = None;
        })
        .map_err(|e| IpcError::io(&e))?;
    Ok(())
}

/// Monta a prévia. Retorna na hora; andamento em `pendrive://progress`, fim em `pendrive://plan`
/// (ou `pendrive://failed`). **Não grava nada no pendrive.**
#[tauri::command]
pub(crate) fn pendrive_plan_start(
    app: AppHandle,
    state: State<'_, AppState>,
    mount: String,
) -> IpcResult<()> {
    require(&app, "pendrive")?;
    crate::commands::lock(&state)
        .as_ref()
        .ok_or_else(IpcError::no_workspace)?;
    start_job(&app, &state, "pendrive-plan", move |app, cancel| {
        let _ = match make_plan(app, &mount, cancel) {
            Ok(Some((summary, pending))) => {
                *guard(&app.state::<AppState>().pendrive_plan) = Some(pending);
                app.emit("pendrive://plan", summary)
            }
            Ok(None) => app.emit("pendrive://canceled", ()),
            Err(e) => app.emit("pendrive://failed", e),
        };
    })
}

#[tauri::command]
pub(crate) fn pendrive_cancel(state: State<'_, AppState>) {
    if let Some(t) = guard(&state.pendrive).as_ref() {
        t.cancel();
    }
}

fn run_apply(app: &AppHandle, pending: &PendingPlan) -> Result<Applied, PlanFailed> {
    let vol = find_removable(&pending.mount)?;
    let key: PendriveKey = key::load(&config_dir(app)?)
        .map_err(|e| IpcError::new(e.code(), &e.to_string()))?
        .ok_or_else(|| IpcError::new("pendrive-no-key", "sem chave"))?;
    let marker = open(&vol.root, &key).map_err(|e| IpcError::new(e.code(), &e.to_string()))?;
    let stamp: String = jiff::Timestamp::now()
        .to_string()
        .chars()
        .take(19)
        .map(|c| if c == ':' { '-' } else { c })
        .collect();
    let root = backup_root(app)?;
    let started = std::time::Instant::now();
    let done = apply_with_progress(
        &vol.root,
        &key,
        &pending.plan,
        &ApplyOptions {
            stamp: &stamp,
            backup_root: &root,
        },
        &mut |p| emit_apply_progress(app, p),
    )
    .map_err(|e| {
        tracing::warn!(error = %e, "não foi possível aplicar no pendrive");
        failed(e.code(), &e.to_string(), Vec::new())
    })?;
    remember_fingerprint(app, &marker.id, &done.fingerprint);
    if let Ok(dir) = config_dir(app) {
        // UTC até o segundo (`AAAA-MM-DDTHH:MM:SSZ`); a UI converte para a hora local do DJ.
        let now: String = jiff::Timestamp::now()
            .to_string()
            .chars()
            .take(19)
            .collect::<String>()
            + "Z";
        pd_known::update(&dir, &marker.id, |r| {
            r.label.clone_from(&vol.label);
            r.prepared.clone_from(&marker.created);
            r.tracks = u32::try_from(pending.tracks).ok();
            r.last_applied = Some(now);
            r.key_fingerprint = key.fingerprint();
        });
    }
    Ok(Applied {
        added: done.added.len(),
        replaced: done.replaced.len(),
        trashed: done.trashed.len(),
        bytes: pending.plan.bytes_to_write,
        stamp,
        seconds: started.elapsed().as_secs(),
    })
}

/// Aplica a última prévia confirmada. Fim em `pendrive://applied` (ou `pendrive://failed`).
#[tauri::command]
pub(crate) fn pendrive_apply_start(app: AppHandle, state: State<'_, AppState>) -> IpcResult<()> {
    require(&app, "pendrive")?;
    let pending = guard(&state.pendrive_plan)
        .take()
        .ok_or_else(|| IpcError::not_found("não há prévia para aplicar"))?;
    start_job(&app, &state, "pendrive-apply", move |app, _| {
        let _ = match run_apply(app, &pending) {
            Ok(done) => app.emit("pendrive://applied", done),
            Err(e) => app.emit("pendrive://failed", e),
        };
    })
}

/// Resultado do pedido de ejeção (`status`: `ejected`, `unsupported` ou `failed`).
#[derive(Debug, Serialize)]
pub(crate) struct EjectDto {
    status: &'static str,
    detail: String,
}

/// Ejeção segura, depois de a gravação estar descarregada: pede ao sistema para desmontar o
/// volume. Só `ejected` autoriza a UI a dizer "pode retirar".
#[tauri::command]
pub(crate) async fn pendrive_eject(app: AppHandle, mount: String) -> IpcResult<EjectDto> {
    require(&app, "pendrive")?;
    let vol = find_removable(&mount)?;
    let outcome =
        tauri::async_runtime::spawn_blocking(move || djpro_pendrive_guard::eject(&vol.root))
            .await
            .map_err(|e| IpcError::new("io", &e.to_string()))?;
    if let djpro_pendrive_guard::EjectOutcome::Failed(reason) = &outcome {
        tracing::warn!(%reason, "o sistema não ejetou o pendrive");
    }
    Ok(EjectDto {
        status: outcome.code(),
        detail: match outcome {
            djpro_pendrive_guard::EjectOutcome::Failed(reason) => reason,
            _ => String::new(),
        },
    })
}

fn pendrive_identity(
    app: &AppHandle,
    mount: &str,
) -> Result<(PathBuf, PendriveKey, String), IpcError> {
    let vol = find_removable(mount)?;
    let key = key::load(&config_dir(app)?)
        .map_err(|e| IpcError::new(e.code(), &e.to_string()))?
        .ok_or_else(|| IpcError::new("pendrive-no-key", "sem chave"))?;
    let marker = open(&vol.root, &key).map_err(|e| IpcError::new(e.code(), &e.to_string()))?;
    Ok((vol.root, key, marker.id))
}

fn dir_stats(dir: &Path) -> (u64, usize) {
    let mut bytes = 0;
    let mut items = 0;
    for e in walkdir::WalkDir::new(dir.join("files"))
        .into_iter()
        .flatten()
    {
        if e.file_type().is_file() {
            bytes += e.metadata().map_or(0, |m| m.len());
            items += 1;
        }
    }
    (bytes, items)
}

#[tauri::command]
pub(crate) fn pendrive_backups(app: AppHandle, mount: String) -> IpcResult<Vec<BackupDto>> {
    require(&app, "pendrive")?;
    let (_, _, id) = pendrive_identity(&app, &mount)?;
    let all = backup::list(&backup_root(&app)?, &id).map_err(|e| IpcError::io(&e))?;
    let excess: Vec<String> = backup::excess(&all, backup::KEEP_BACKUPS)
        .into_iter()
        .map(|b| b.stamp)
        .collect();
    // Do mais novo ao mais antigo, como a tela mostra.
    Ok(all
        .iter()
        .rev()
        .map(|b| {
            let (bytes, items) = dir_stats(&b.dir);
            BackupDto {
                stamp: b.stamp.clone(),
                bytes,
                items,
                excess: excess.contains(&b.stamp),
            }
        })
        .collect())
}

/// Desfaz uma aplicação: restaura o backup dela e traz de volta o que foi para a lixeira.
#[tauri::command]
pub(crate) fn pendrive_restore(app: AppHandle, mount: String, stamp: String) -> IpcResult<()> {
    require(&app, "pendrive")?;
    let (root, key, id) = pendrive_identity(&app, &mount)?;
    let info = backup::list(&backup_root(&app)?, &id)
        .map_err(|e| IpcError::io(&e))?
        .into_iter()
        .find(|b| b.stamp == stamp)
        .ok_or_else(|| IpcError::not_found("backup inexistente"))?;
    restore(&root, &key, &info.dir).map_err(|e| {
        tracing::warn!(error = %e, "não foi possível restaurar o backup");
        IpcError::new(e.code(), &e.to_string())
    })?;
    if let Ok(fp) = manifest::fingerprint(&root) {
        remember_fingerprint(&app, &id, &fp);
    }
    Ok(())
}

/// Um áudio na lixeira do DJPro no pendrive (`.djpro/trash/`).
#[derive(Debug, Serialize)]
pub(crate) struct TrashItemDto {
    /// Carimbo da aplicação que o descartou (subpasta da lixeira).
    stamp: String,
    /// Onde ele estava no pendrive.
    path: String,
    size: u64,
}

/// Lista os áudios que o DJPro descartou e guardou na lixeira do pendrive. Só leitura.
#[tauri::command]
pub(crate) fn pendrive_trash_list(app: AppHandle, mount: String) -> IpcResult<Vec<TrashItemDto>> {
    require(&app, "pendrive")?;
    let (root, key, _) = pendrive_identity(&app, &mount)?;
    let items = trash::list(&root, &key).map_err(|e| IpcError::new(e.code(), &e.to_string()))?;
    Ok(items
        .into_iter()
        .map(|i| TrashItemDto {
            stamp: i.stamp,
            path: i.path,
            size: i.size,
        })
        .collect())
}

/// Traz um áudio da lixeira de volta ao lugar de onde saiu. Não sobrescreve nada.
#[tauri::command]
pub(crate) fn pendrive_trash_restore(
    app: AppHandle,
    mount: String,
    stamp: String,
    path: String,
) -> IpcResult<()> {
    require(&app, "pendrive")?;
    let (root, key, id) = pendrive_identity(&app, &mount)?;
    trash::restore_item(&root, &key, &stamp, &path).map_err(|e| {
        tracing::warn!(error = %e, "não foi possível trazer o arquivo da lixeira");
        IpcError::new(e.code(), &e.to_string())
    })?;
    // O DJPro mesmo mudou o pendrive: a próxima prévia não deve estranhar.
    if let Ok(fp) = manifest::fingerprint(&root) {
        remember_fingerprint(&app, &id, &fp);
    }
    Ok(())
}

/// Apaga um backup **excedente**, depois de o DJ confirmar. Os 10 mais recentes nunca saem.
#[tauri::command]
pub(crate) fn pendrive_backup_delete(
    app: AppHandle,
    mount: String,
    stamp: String,
) -> IpcResult<()> {
    require(&app, "pendrive")?;
    let (_, _, id) = pendrive_identity(&app, &mount)?;
    let all = backup::list(&backup_root(&app)?, &id).map_err(|e| IpcError::io(&e))?;
    let target = backup::excess(&all, backup::KEEP_BACKUPS)
        .into_iter()
        .find(|b| b.stamp == stamp)
        .ok_or_else(|| {
            IpcError::not_found("só backups além dos 10 mais recentes podem ser apagados")
        })?;
    backup::delete(&target).map_err(|e| IpcError::io(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(
        kind: &str,
        slot: Option<&str>,
        pos: i64,
        len: Option<i64>,
        state: &str,
    ) -> db_cues::Cue {
        db_cues::Cue {
            id: 1,
            kind: kind.into(),
            slot: slot.map(Into::into),
            position_ms: pos,
            length_ms: len,
            label: Some("Drop".into()),
            color: None,
            state: state.into(),
        }
    }

    #[test]
    fn cues_map_slots_loops_and_skip_suggestions() {
        let cues = to_pd_cues(&[
            cue("hot", Some("A"), 1000, None, "active"),
            cue("hot", Some("C"), 3000, None, "active"),
            cue("memory", None, 500, None, "active"),
            cue("loop", None, 2000, Some(4000), "active"),
            cue("hot", Some("B"), 9000, None, "suggested"),
        ]);
        let slots: Vec<u8> = cues.iter().map(|c| c.slot).collect();
        // A = 1, C = 3, memória = 0; o loop sem letra também é de memória; sugestão fica de fora.
        assert_eq!(slots, vec![1, 3, 0, 0]);
        assert_eq!(cues[3].end_ms, Some(6000));
        assert_eq!(cues[0].comment, "Drop");
    }

    /// Ida e volta: cues lidos de um pendrive do Rekordbox, passados pelo mesmo mapeamento da
    /// importação, voltam ao pendrive com o mesmo slot, posição, loop e comentário.
    #[test]
    fn cues_do_rekordbox_voltam_iguais_ao_pendrive() {
        let original = vec![
            PdCue {
                slot: 1,
                start_ms: 1000,
                end_ms: None,
                comment: "Drop".into(),
                ..PdCue::default()
            },
            PdCue {
                slot: 8,
                start_ms: 64250,
                end_ms: None,
                comment: "Outro".into(),
                ..PdCue::default()
            },
            PdCue {
                slot: 0,
                start_ms: 500,
                end_ms: None,
                comment: "Drop".into(),
                ..PdCue::default()
            },
            PdCue {
                slot: 0,
                start_ms: 2000,
                end_ms: Some(6000),
                comment: "Drop".into(),
                ..PdCue::default()
            },
            PdCue {
                slot: 3,
                start_ms: 8000,
                end_ms: Some(9000),
                comment: "Drop".into(),
                ..PdCue::default()
            },
        ];
        // O que a importação grava no banco e o que a exportação lê de volta.
        let in_db: Vec<db_cues::Cue> = djpro_device_import::new_cues_of(&original)
            .into_iter()
            .map(|n| {
                let letter = n.slot.map(|s| char::from(b'A' + s).to_string());
                let kind = match (&letter, n.length_ms) {
                    (Some(_), _) => "hot",
                    (None, Some(_)) => "loop",
                    (None, None) => "memory",
                };
                db_cues::Cue {
                    id: 1,
                    kind: kind.into(),
                    slot: letter,
                    position_ms: n.position_ms,
                    length_ms: n.length_ms,
                    label: n.label,
                    color: None,
                    state: "active".into(),
                }
            })
            .collect();
        let back = to_pd_cues(&in_db);
        let key = |c: &PdCue| (c.slot, c.start_ms, c.end_ms, c.comment.clone());
        assert_eq!(
            original.iter().map(key).collect::<Vec<_>>(),
            back.iter().map(key).collect::<Vec<_>>()
        );
    }

    /// Medição manual: `cargo test -p djpro-app --release -- --ignored --nocapture bench_analise`.
    /// Gera 24 WAVs de 3 min e compara a análise em série com a do pool adaptativo.
    #[test]
    #[ignore = "medição manual"]
    #[allow(
        clippy::unwrap_used,
        clippy::print_stdout,
        clippy::cast_possible_truncation
    )]
    fn bench_analise_serie_vs_pool() {
        use std::time::Instant;
        let dir = tempfile::tempdir().unwrap();
        let (rate, secs) = (44_100u32, 180u32);
        let rows: Vec<export::ExportRow> = (0..24u32)
            .map(|i| {
                let n = rate * secs;
                let mut data = Vec::with_capacity(n as usize * 4);
                for k in 0..n {
                    let t = f64::from(k) / f64::from(rate);
                    let beat = (t * (2.0 + f64::from(i) * 0.01)).fract();
                    let v = ((t * 110.0 * std::f64::consts::TAU).sin()
                        * (-beat * 8.0).exp()
                        * 20000.0) as i16;
                    data.extend_from_slice(&v.to_le_bytes());
                    data.extend_from_slice(&v.to_le_bytes());
                }
                let mut wav = b"RIFF".to_vec();
                wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
                wav.extend_from_slice(b"WAVEfmt ");
                wav.extend_from_slice(&16u32.to_le_bytes());
                wav.extend_from_slice(&[1, 0, 2, 0]);
                wav.extend_from_slice(&rate.to_le_bytes());
                wav.extend_from_slice(&(rate * 4).to_le_bytes());
                wav.extend_from_slice(&[4, 0, 16, 0]);
                wav.extend_from_slice(b"data");
                wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
                wav.extend_from_slice(&data);
                let path = dir.path().join(format!("t{i}.wav"));
                fs::write(&path, wav).unwrap();
                export::ExportRow {
                    id: djpro_core::ids::TrackId(i64::from(i) + 1),
                    path,
                    rel_path: format!("t{i}.wav"),
                    file_size: 0,
                    title: None,
                    artist: None,
                    genre: None,
                    bpm: None,
                    key: None,
                    rating: 0,
                    year: None,
                    version: None,
                    album: None,
                    comment: None,
                    format: "wav".into(),
                    bitrate: None,
                    sample_rate: None,
                    bit_depth: None,
                    channels: None,
                    duration_ms: None,
                    created_at: 0,
                    first_beat_ms: None,
                }
            })
            .collect();
        let run = |workers: usize| {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap();
            let t = Instant::now();
            let ok = pool.install(|| {
                rows.par_iter()
                    .filter_map(|r| analyze_audio(r, true))
                    .count()
            });
            assert_eq!(ok, rows.len());
            t.elapsed()
        };
        let auto = worker_count();
        println!("série (1 worker): {:?}", run(1));
        println!("pool adaptativo ({auto} workers): {:?}", run(auto));
    }

    #[test]
    fn master_db_id_is_stable_and_never_zero() {
        let a = master_db_id("0198-abc");
        assert_eq!(a, master_db_id("0198-abc"));
        assert_ne!(a, 0);
        assert_ne!(a, master_db_id("0198-abd"));
    }

    #[test]
    fn keys_in_camelot_and_musical_notation_become_rekordbox_names() {
        assert_eq!(rekordbox_key("8A"), Some("Am"));
        assert_eq!(rekordbox_key("8B"), Some("C"));
        assert_eq!(rekordbox_key("Am"), Some("Am"));
        assert_eq!(rekordbox_key("12B"), Some("E"));
        assert_eq!(rekordbox_key("xx"), None);
        assert_eq!(rekordbox_key(""), None);
    }

    #[test]
    fn all_twenty_four_camelot_keys_have_a_rekordbox_name() {
        let mut names = std::collections::BTreeSet::new();
        for n in 1..=12 {
            for l in ["A", "B"] {
                let name = rekordbox_key(&format!("{n}{l}"));
                assert!(name.is_some(), "{n}{l} sem nome");
                names.extend(name);
            }
        }
        assert_eq!(names.len(), 24);
        // Os dois tons menores com sustenido usam a grafia do Rekordbox.
        assert_eq!(rekordbox_key("12A"), Some("Dbm"));
        assert_eq!(rekordbox_key("1A"), Some("Abm"));
    }

    #[test]
    fn grid_start_prefers_saved_then_detected_then_zero() {
        // Primeira batida salva vence.
        assert_eq!(
            grid_start(Some(128.0), Some(40.0), Some((127.0, 90.0))),
            Some((128.0, 40.0))
        );
        // BPM de tag e sem batida salva: usa a detectada, mantendo o BPM do catálogo.
        assert_eq!(
            grid_start(Some(128.0), None, Some((127.0, 90.0))),
            Some((128.0, 90.0))
        );
        // Detecção falhou: só então 0 ms.
        assert_eq!(grid_start(Some(128.0), None, None), Some((128.0, 0.0)));
        // Sem BPM no catálogo: tudo vem da detecção, e sem ela a faixa fica de fora.
        assert_eq!(
            grid_start(None, None, Some((127.0, 90.0))),
            Some((127.0, 90.0))
        );
        assert_eq!(grid_start(None, None, None), None);
    }

    #[test]
    fn day_formats_unix_seconds() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(1_796_606_000), "2026-12-07");
    }
}
