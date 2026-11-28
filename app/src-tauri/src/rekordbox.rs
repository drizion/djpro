//! Integração com o Rekordbox (spec §14.2): gera o `rekordbox.xml` com as faixas e playlists
//! que espelham a estrutura de pastas da exportação.

// `#[tauri::command]` recebe `State` por valor por definição.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use djpro_core::history::Origin;
use djpro_db::export::{self, ExportRow};
use djpro_export::{ExportConfig, ExportTrack, plan};
use djpro_integrations::rekordbox::{CuePoint, Node, Track, playlists_from_paths, write_xml};
use serde::Serialize;
use tauri::State;

use crate::{
    error::{IpcError, IpcResult},
    state::AppState,
};

/// Nome da pasta de playlists dentro do Rekordbox.
const ROOT_FOLDER: &str = "DJPro";
/// Playlist para arquivos soltos numa pasta que também tem subpastas.
const LOOSE_PLAYLIST: &str = "Outras";

#[derive(Debug, Serialize)]
pub(crate) struct RekordboxReport {
    tracks: usize,
    playlists: usize,
    path: String,
}

/// `AAAA-MM-DD` (UTC) a partir de segundos Unix (algoritmo de dias civis).
fn date(secs: i64) -> Option<String> {
    if secs < 0 {
        return None;
    }
    let z = secs / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

fn to_cues(cues: Vec<djpro_db::cues::Cue>) -> Vec<CuePoint> {
    cues.into_iter()
        .filter(|c| c.state == "active" && c.kind != "loop")
        .map(|c| CuePoint {
            slot: c
                .slot
                .as_deref()
                .and_then(|s| s.bytes().next())
                .map(|b| b.saturating_sub(b'A').min(7)),
            start_ms: c.position_ms,
            name: c.label,
            color: c.color,
        })
        .collect()
}

fn to_track(r: &ExportRow, path: PathBuf, cues: Vec<CuePoint>) -> Track {
    Track {
        id: r.id.0,
        title: r.title.clone(),
        artist: r.artist.clone(),
        album: r.album.clone(),
        genre: r.genre.clone(),
        comments: r.comment.clone(),
        mix: r.version.clone(),
        tonality: r.key.clone(),
        format: r.format.clone(),
        size: r.file_size,
        duration_ms: r.duration_ms,
        year: r.year,
        bpm: r.bpm,
        bitrate: r.bitrate,
        sample_rate: r.sample_rate,
        rating: r.rating,
        date_added: date(r.created_at),
        first_beat_ms: r.first_beat_ms,
        path,
        cues,
    }
}

fn count_playlists(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|n| match n {
            Node::Playlist { .. } => 1,
            Node::Folder { children, .. } => count_playlists(children),
        })
        .sum()
}

/// Gera o XML em `output`. As playlists seguem `config` (a mesma estrutura de pastas da
/// exportação). Com `copies_root`, cada faixa aponta para a cópia exportada ali; sem ele, para o
/// arquivo na biblioteca. Um arquivo que já existia vai para a lixeira antes (recuperável) e a
/// criação entra no histórico.
#[tauri::command]
#[allow(clippy::too_many_lines)]
pub(crate) fn rekordbox_export(
    state: State<'_, AppState>,
    config: ExportConfig,
    copies_root: Option<String>,
    output: String,
) -> IpcResult<RekordboxReport> {
    let out = PathBuf::from(&output);
    if out.file_name().is_none() {
        return Err(IpcError {
            code: "invalid-value",
            detail: "arquivo de saída inválido".into(),
        });
    }
    let rows = state.with_db(|c| export::tracks(c, None))?;
    let tracks: Vec<ExportTrack> = rows
        .iter()
        .map(|r| {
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
        })
        .collect();
    let p = plan(&tracks, &config);

    let entries: Vec<(i64, &str)> = p
        .items
        .iter()
        .map(|i| (i.id, i.dest_rel.as_str()))
        .collect();
    let playlists = playlists_from_paths(&entries, LOOSE_PLAYLIST);
    let xml_tracks: Vec<Track> = rows
        .iter()
        .zip(&p.items)
        .map(|(r, item)| {
            let path = match &copies_root {
                Some(root) => item
                    .dest_rel
                    .split('/')
                    .fold(PathBuf::from(root), |a, c| a.join(c)),
                None => r.path.clone(),
            };
            // Os cues são da gravação e já vêm na posição deste arquivo.
            let cues = state
                .with_db(|c| djpro_db::cues::list(c, r.id))
                .map(to_cues)
                .unwrap_or_default();
            to_track(r, path, cues)
        })
        .collect();
    let xml = write_xml(&xml_tracks, &playlists, ROOT_FOLDER);

    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| IpcError {
            code: "io",
            detail: e.to_string(),
        })?;
    }
    if out.exists() {
        trash::delete(&out).map_err(|e| IpcError {
            code: "trash-failed",
            detail: e.to_string(),
        })?;
    }
    let tmp = out.with_extension("xml.djpro-tmp");
    std::fs::write(&tmp, xml)
        .and_then(|()| std::fs::rename(&tmp, &out))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            IpcError {
                code: "io",
                detail: e.to_string(),
            }
        })?;

    let now = jiff::Timestamp::now().as_second();
    state.with_db(|c| {
        export::record_exported(
            c,
            &[(None, out.clone())],
            "history-rekordbox",
            &output,
            &Origin::Integration("rekordbox".into()),
            now,
        )
    })?;
    Ok(RekordboxReport {
        tracks: xml_tracks.len(),
        playlists: count_playlists(&playlists),
        path: output,
    })
}

#[cfg(test)]
mod tests {
    use super::date;

    #[test]
    fn civil_dates() {
        assert_eq!(date(0).as_deref(), Some("1970-01-01"));
        assert_eq!(date(951_782_400).as_deref(), Some("2000-02-29"));
        assert_eq!(date(1_795_873_537).as_deref(), Some("2026-11-28"));
        assert_eq!(date(-1), None);
    }
}
