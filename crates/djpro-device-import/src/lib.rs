//! Importar uma Device Library do Rekordbox (pendrive) para a biblioteca do DJPro (spec §14.2.9,
//! experimental).
//!
//! - [`build_plan`] **só lê**: abre o pendrive somente para leitura (guarda), casa as faixas com a
//!   biblioteca e calcula o que mudaria. É a prévia.
//! - [`apply`] grava na biblioteca do **DJPro** (nunca no pendrive), cada passo como uma ação do
//!   histórico (desfazível): metadados, cues, grade e playlists.
//!
//! Faixas que ainda não estão na biblioteca entram por [`copy_new`], que copia o áudio do pendrive
//! para uma pasta da biblioteca (nunca sobrescreve) e as registra como uma ação do histórico;
//! depois disso o plano é refeito e elas passam a ser faixas "que já existem".

use djpro_core::{history::Origin, ids::TrackId};
use djpro_db::{
    cues::NewCue,
    edit::{Edit, Field},
    export::{ExportRow, LibraryFile},
};
use djpro_pendrive::{
    cues::Cue,
    import_preview::{Candidate, Match, classify, file_name_of},
    model::ExportTrack,
    reader::{Source, read_library},
};
use djpro_pendrive_guard::{ReadOnlyError, RekordboxSource};
use rusqlite::Connection;
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Pendrive(#[from] djpro_pendrive::reader::ReadError),
    #[error(transparent)]
    Guard(#[from] ReadOnlyError),
    #[error(transparent)]
    Db(#[from] djpro_db::Error),
    #[error("a área de trabalho não tem pasta de músicas para receber as faixas novas")]
    NoDestination,
}

impl Error {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Pendrive(_) => "pendrive-unreadable",
            Self::Guard(e) => e.code(),
            Self::Db(e) => e.code(),
            Self::NoDestination => "device-import-no-destination",
        }
    }
}

/// O que fazer com uma faixa do pendrive.
#[derive(Debug, Clone)]
pub struct PlanTrack {
    /// Id da faixa no pendrive (as playlists citam este id).
    pub device_id: u32,
    pub title: String,
    pub artist: String,
    /// Caminho do áudio no pendrive (`/Contents/Artista/faixa.mp3`).
    pub file_path: String,
    /// Tamanho do áudio no pendrive, se o arquivo existe.
    pub size: Option<u64>,
    pub kind: Match,
    pub edits: Vec<Edit>,
    pub cues: Vec<NewCue>,
    /// Primeiro tempo 1 da grade, em ms, se a biblioteca ainda não tem grade para a faixa.
    pub first_beat_ms: Option<f64>,
    pub has_grid: bool,
    pub warned: bool,
}

/// Uma pasta ou playlist do pendrive.
#[derive(Debug, Clone)]
pub struct PlanPlaylist {
    pub id: u32,
    pub parent_id: u32,
    pub name: String,
    pub is_folder: bool,
    /// Ids do pendrive.
    pub device_track_ids: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub source: Source,
    pub device_name: String,
    pub tracks: Vec<PlanTrack>,
    pub playlists: Vec<PlanPlaylist>,
}

/// Números para mostrar na prévia e depois da aplicação.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub tracks: usize,
    pub existing: usize,
    pub new: usize,
    /// Bytes de áudio das faixas novas (o que [`copy_new`] copiaria).
    pub new_bytes: u64,
    /// Faixas novas copiadas (só depois de [`copy_new`]).
    pub copied: usize,
    pub no_audio: usize,
    pub with_grid: usize,
    pub with_warnings: usize,
    pub tracks_changed: usize,
    pub fields_changed: usize,
    pub cues_new: usize,
    pub grids_new: usize,
    pub playlists: usize,
    pub playlists_new: usize,
    /// Exemplos "Artista — Título" de faixas novas (não importadas nesta etapa).
    pub new_samples: Vec<String>,
}

impl Plan {
    #[must_use]
    pub fn summary(&self) -> Summary {
        let mut s = Summary {
            tracks: self.tracks.len(),
            playlists: self.playlists.iter().filter(|p| !p.is_folder).count(),
            ..Summary::default()
        };
        for t in &self.tracks {
            s.with_grid += usize::from(t.has_grid);
            s.with_warnings += usize::from(t.warned);
            match t.kind {
                Match::Existing { .. } => {
                    s.existing += 1;
                    s.tracks_changed += usize::from(!t.edits.is_empty());
                    s.fields_changed += t.edits.len();
                    s.cues_new += t.cues.len();
                    s.grids_new += usize::from(t.first_beat_ms.is_some());
                }
                Match::New => {
                    s.new += 1;
                    s.new_bytes += t.size.unwrap_or(0);
                    if s.new_samples.len() < 5 {
                        s.new_samples.push(format!("{} — {}", t.artist, t.title));
                    }
                }
                Match::NoAudio => s.no_audio += 1,
            }
        }
        s.playlists_new = self.playlists.len();
        s
    }
}

/// Cues do pendrive como cues a importar: hot cue A a H (os demais não cabem) e memória.
#[must_use]
pub fn new_cues_of(cues: &[Cue]) -> Vec<NewCue> {
    cues.iter()
        .filter(|c| c.slot <= 8)
        .map(|c| NewCue {
            slot: c.slot.checked_sub(1),
            position_ms: i64::from(c.start_ms),
            length_ms: c.end_ms.map(|e| i64::from(e) - i64::from(c.start_ms)),
            label: Some(c.comment.clone()).filter(|l| !l.is_empty()),
            color: None,
        })
        .collect()
}

/// Edições que o pendrive propõe: só preenche o que está vazio, a menos que `overwrite`.
fn edits_for(r: &ExportRow, t: &ExportTrack, overwrite: bool) -> Vec<Edit> {
    let mut out = Vec::new();
    let mut text = |field: Field, current: &Option<String>, new: &str| {
        let new = new.trim();
        if !new.is_empty()
            && (overwrite || current.as_deref().is_none_or(|c| c.trim().is_empty()))
            && current.as_deref() != Some(new)
        {
            out.push(Edit {
                field,
                value: Some(new.to_owned()),
            });
        }
    };
    text(Field::Title, &r.title, &t.title);
    text(Field::Artist, &r.artist, &t.artist);
    text(Field::Album, &r.album, &t.album);
    text(Field::Genre, &r.genre, &t.genre);
    text(Field::Key, &r.key, t.key.as_deref().unwrap_or_default());
    text(Field::Version, &r.version, &t.mix_name);
    text(Field::Comment, &r.comment, &t.comment);
    if t.year > 0 && (overwrite || r.year.is_none()) && r.year != Some(i32::from(t.year)) {
        out.push(Edit {
            field: Field::Year,
            value: Some(t.year.to_string()),
        });
    }
    let bpm = f64::from(t.tempo_x100) / 100.0;
    if t.tempo_x100 > 0
        && (overwrite || r.bpm.is_none())
        && r.bpm.is_none_or(|c| (c - bpm).abs() > 0.005)
    {
        out.push(Edit {
            field: Field::Bpm,
            value: Some(format!("{bpm:.2}")),
        });
    }
    if t.rating > 0 && (overwrite || r.rating == 0) && r.rating != t.rating {
        out.push(Edit {
            field: Field::Rating,
            value: Some(t.rating.to_string()),
        });
    }
    out
}

fn candidates(files: &[LibraryFile]) -> Vec<Candidate> {
    files
        .iter()
        .filter_map(|f| {
            Some(Candidate {
                id: f.id.0,
                file_name: file_name_of(&f.rel_path),
                file_size: f.file_size?,
                quick_hash: f.quick_hash.clone(),
            })
        })
        .collect()
}

/// Lê o pendrive (somente leitura) e monta o plano. Não grava nada em lugar nenhum.
///
/// # Errors
///
/// Se o banco do pendrive não puder ser lido ou a biblioteca falhar.
pub fn build_plan(
    conn: &Connection,
    source: &RekordboxSource,
    overwrite: bool,
) -> Result<Plan, Error> {
    let lib = read_library(&mut |p| {
        source
            .read(p)
            .map_err(|e| std::io::Error::other(e.to_string()))
    })?;
    let rows = djpro_db::export::tracks(conn, None)?;
    let candidates = candidates(&djpro_db::export::library_files(conn)?);

    let mut tracks = Vec::with_capacity(lib.tracks.len());
    for t in &lib.tracks {
        let m = &t.meta;
        let resolved = source.resolve(&m.file_path).ok();
        let size = resolved
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|md| md.len());
        let kind = classify(
            &m.file_path,
            size,
            || {
                resolved
                    .as_ref()
                    .and_then(|p| djpro_scan::quick_hash(p).ok())
            },
            &candidates,
        );
        let (mut edits, mut cues, mut first_beat_ms) = (Vec::new(), Vec::new(), None);
        if let Match::Existing { id, .. } = kind
            && let Some(row) = rows.iter().find(|r| r.id.0 == id)
        {
            edits = edits_for(row, m, overwrite);
            cues = djpro_db::cues::missing(conn, row.id, &new_cues_of(&m.cues))?;
            if row.first_beat_ms.is_none() {
                first_beat_ms = t.grid.as_ref().and_then(|g| {
                    g.beats
                        .iter()
                        .find(|b| b.number == 1)
                        .map(|b| (f64::from(b.time_ms) + f64::from(g.offset_ms)).max(0.0))
                });
            }
        }
        tracks.push(PlanTrack {
            device_id: m.id,
            title: m.title.clone(),
            artist: m.artist.clone(),
            file_path: m.file_path.clone(),
            size,
            kind,
            edits,
            cues,
            first_beat_ms,
            has_grid: t.grid.is_some(),
            warned: !t.warnings.is_empty(),
        });
    }
    let playlists = lib
        .library
        .playlists
        .iter()
        .map(|p| PlanPlaylist {
            id: p.id,
            parent_id: p.parent_id,
            name: p.name.clone(),
            is_folder: p.is_folder,
            device_track_ids: p.track_ids.clone(),
        })
        .collect();
    Ok(Plan {
        source: lib.source,
        device_name: lib.library.device_name.clone(),
        tracks,
        playlists,
    })
}

/// Grava o plano na biblioteca do DJPro. Cada passo é uma ação do histórico:
/// metadados (uma), cues (uma), cada grade e cada playlist ou pasta criada.
///
/// As playlists vão para uma pasta nova `Rekordbox: <nome do aparelho>` e levam só as faixas que
/// já estão na biblioteca.
///
/// # Errors
///
/// Se o banco recusar alguma gravação (as anteriores continuam no histórico e podem ser desfeitas).
pub fn apply(conn: &mut Connection, plan: &Plan, now: i64) -> Result<Summary, Error> {
    let origin = Origin::Integration("rekordbox".into());
    let id_of = |t: &PlanTrack| match t.kind {
        Match::Existing { id, .. } => Some(TrackId(id)),
        _ => None,
    };

    let edits: Vec<(TrackId, Vec<Edit>)> = plan
        .tracks
        .iter()
        .filter(|t| !t.edits.is_empty())
        .filter_map(|t| Some((id_of(t)?, t.edits.clone())))
        .collect();
    djpro_db::edit::apply_each(
        conn,
        &edits,
        "history-rekordbox-import",
        &origin,
        Some("integrations"),
        now,
    )?;

    let cues: Vec<(TrackId, NewCue)> = plan
        .tracks
        .iter()
        .filter_map(|t| Some((id_of(t)?, &t.cues)))
        .flat_map(|(id, cs)| cs.iter().map(move |c| (id, c.clone())))
        .collect();
    djpro_db::cues::add_many(conn, &cues, &origin, now)?;

    for t in &plan.tracks {
        if let (Some(id), Some(ms)) = (id_of(t), t.first_beat_ms) {
            djpro_db::cues::set_beatgrid(conn, id, ms, &origin, now)?;
        }
    }

    import_playlists(conn, plan, now)?;
    Ok(plan.summary())
}

/// Cria a pasta e as playlists, com nomes livres (`Nome (2)` se já existir).
fn import_playlists(conn: &mut Connection, plan: &Plan, now: i64) -> Result<(), Error> {
    use std::collections::HashMap;
    if plan.playlists.is_empty() {
        return Ok(());
    }
    let library_id: HashMap<u32, i64> = plan
        .tracks
        .iter()
        .filter_map(|t| match t.kind {
            Match::Existing { id, .. } => Some((t.device_id, id)),
            _ => None,
        })
        .collect();
    let create = |conn: &mut Connection, name: &str, parent: Option<i64>, folder: bool| {
        let mut n = 1;
        loop {
            let candidate = if n == 1 {
                name.to_owned()
            } else {
                format!("{name} ({n})")
            };
            match djpro_db::manual_playlists::create(conn, &candidate, parent, folder, now) {
                Ok((id, _)) => return Ok(id),
                Err(djpro_db::Error::Invalid { field: "name", .. }) if n < 20 => n += 1,
                Err(e) => return Err(e),
            }
        }
    };
    let root = create(
        conn,
        &format!("Rekordbox: {}", plan.device_name),
        None,
        true,
    )?;
    // Pais antes dos filhos: o pendrive pode listá-los em qualquer ordem.
    let mut made: HashMap<u32, i64> = HashMap::new();
    let mut pending: Vec<&PlanPlaylist> = plan.playlists.iter().collect();
    while !pending.is_empty() {
        let before = pending.len();
        let mut rest = Vec::new();
        for p in pending {
            let parent = if p.parent_id == 0 {
                Some(root)
            } else if let Some(id) = made.get(&p.parent_id) {
                Some(*id)
            } else {
                rest.push(p);
                continue;
            };
            let id = create(conn, &p.name, parent, p.is_folder)?;
            made.insert(p.id, id);
            if !p.is_folder {
                let ids: Vec<i64> = p
                    .device_track_ids
                    .iter()
                    .filter_map(|d| library_id.get(d).copied())
                    .collect();
                djpro_db::manual_playlists::add_tracks(conn, id, &ids, now)?;
            }
        }
        pending = rest;
        if pending.len() == before {
            break; // pai que não existe: o que sobrou fica de fora, sem travar.
        }
    }
    Ok(())
}

/// Resultado de [`copy_new`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyReport {
    pub copied: usize,
    /// Já havia um arquivo igual no destino (não foi copiado de novo).
    pub already_there: usize,
    /// Falhas, no formato "caminho: motivo". A faixa fica de fora, as demais seguem.
    pub failed: Vec<String>,
}

/// Troca o que o sistema de arquivos não aceita em um nome.
fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim();
    if cleaned.is_empty() {
        "pendrive".into()
    } else {
        cleaned.into()
    }
}

/// Caminho de destino de uma faixa: a estrutura de `Contents/` do pendrive, dentro de `dir`.
/// Só aceita componentes normais (um banco adulterado não escapa da pasta).
fn target_of(dir: &std::path::Path, file_path: &str) -> Option<std::path::PathBuf> {
    let rel = file_path.trim_start_matches('/');
    let rel = rel
        .split_once('/')
        .filter(|(first, _)| first.eq_ignore_ascii_case("Contents"))
        .map_or(rel, |(_, rest)| rest);
    let mut out = dir.to_path_buf();
    let mut any = false;
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':']) {
            return None;
        }
        out.push(part);
        any = true;
    }
    any.then_some(out)
}

/// Um nome livre: `faixa.mp3`, `faixa (2).mp3`…
fn free_name(path: &std::path::Path) -> std::path::PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..10_000)
        .map(|n| path.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| path.to_path_buf())
}

/// Copia o áudio das faixas **novas** do pendrive para uma pasta da biblioteca
/// (`<primeira pasta de músicas>/Rekordbox - <nome do pendrive>/…`, com a estrutura de
/// `Contents/`) e as registra como uma ação `file_op` do histórico (desfazer manda as cópias
/// para a lixeira). Nunca sobrescreve: nome ocupado ganha ` (2)`, e arquivo igual já no destino
/// não é copiado de novo.
///
/// Depois, refaça o plano ([`build_plan`]): as cópias passam a casar como faixas que já existem.
///
/// # Errors
///
/// Se a área de trabalho não tiver pasta de músicas, ou o banco recusar o registro. Falha ao
/// copiar um arquivo não interrompe: entra em [`CopyReport::failed`].
pub fn copy_new(
    conn: &mut Connection,
    source: &RekordboxSource,
    plan: &Plan,
    now: i64,
) -> Result<CopyReport, Error> {
    let (source_id, root) = djpro_db::relocate::source_roots(conn)?
        .into_iter()
        .map(|(id, root)| (id, std::path::PathBuf::from(root)))
        .find(|(_, root)| root.is_dir())
        .ok_or(Error::NoDestination)?;
    let dir = root.join(format!("Rekordbox - {}", safe_name(&plan.device_name)));
    let mut report = CopyReport::default();
    let mut items = Vec::new();
    for t in plan.tracks.iter().filter(|t| t.kind == Match::New) {
        let fail = |report: &mut CopyReport, why: String| {
            report.failed.push(format!("{}: {why}", t.file_path));
        };
        let (Some(wanted), Ok(from)) =
            (target_of(&dir, &t.file_path), source.resolve(&t.file_path))
        else {
            fail(&mut report, "caminho inválido".into());
            continue;
        };
        if let (Ok(a), Ok(b)) = (std::fs::metadata(&wanted), std::fs::metadata(&from))
            && a.len() == b.len()
        {
            report.already_there += 1;
            continue;
        }
        let target = free_name(&wanted);
        if let Some(parent) = target.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            fail(&mut report, e.to_string());
            continue;
        }
        if let Err(e) = std::fs::copy(&from, &target) {
            // Só o que acabamos de criar.
            let _ = std::fs::remove_file(&target);
            fail(&mut report, e.to_string());
            continue;
        }
        if let Some(scanned) = djpro_scan::scan_file(&root, &target) {
            items.push(djpro_db::imported_files::Copied {
                source_id,
                scanned,
                path: target,
            });
            report.copied += 1;
        } else {
            let _ = std::fs::remove_file(&target);
            fail(&mut report, "formato de áudio desconhecido".into());
        }
    }
    let origin = Origin::Integration("rekordbox".into());
    djpro_db::imported_files::record_copied(
        conn,
        &items,
        "history-device-import-copy",
        &origin,
        now,
    )?;
    Ok(report)
}
