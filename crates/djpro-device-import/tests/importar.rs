//! Importa um pendrive montado pelo compositor para uma biblioteca escaneada, confere o que
//! entra, que o pendrive não muda e que o histórico desfaz.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use djpro_core::{
    jobs::{CancelToken, JobProgress, ProgressSink},
    workspace::Workspace,
};
use djpro_pendrive::{
    anlz::{Beat, BeatGrid},
    compose::{ComposeInput, ComposeTrack, compose},
    cues::Cue,
    model::{ExportPlaylist, ExportTrack},
    waveform::WaveformBuilder,
};

struct Quiet;
impl ProgressSink for Quiet {
    fn report(&self, _: JobProgress) {}
}

fn wav(path: &Path, freq: f32) {
    let rate = 44_100_u32;
    let n = rate * 3;
    let data_len = n * 2;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16_u32.to_le_bytes());
    b.extend_from_slice(&1_u16.to_le_bytes());
    b.extend_from_slice(&1_u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2_u16.to_le_bytes());
    b.extend_from_slice(&16_u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let s = ((i as f32 / rate as f32) * freq * std::f32::consts::TAU).sin() * 8000.0;
        #[allow(clippy::cast_possible_truncation)]
        b.extend_from_slice(&(s as i16).to_le_bytes());
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b).unwrap();
}

fn files_of(dir: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let md = e.metadata().unwrap();
        if md.is_dir() {
            out.extend(files_of(&e.path()));
        } else {
            out.push((e.path().display().to_string(), md.len()));
        }
    }
    out.sort();
    out
}

/// Biblioteca com `um.wav` e um pendrive com `um.wav` (cópia) e `dois.wav` (novo).
#[allow(clippy::too_many_lines)]
fn fixture() -> (tempfile::TempDir, rusqlite::Connection, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("musicas");
    wav(&music.join("um.wav"), 440.0);

    let mut ws = Workspace::create(dir.path().join("lib.djpro"), "teste").unwrap();
    ws.add_source(music.clone());
    ws.save().unwrap();
    let mut conn = djpro_db::open(&ws.cache_dir()).unwrap();
    djpro_scan::scan_workspace(&ws, &mut conn, &Quiet, &CancelToken::default()).unwrap();

    let tracks: Vec<ComposeTrack> = [("um.wav", 440.0_f32, 1_u32), ("dois.wav", 880.0, 2)]
        .into_iter()
        .map(|(name, freq, id)| {
            let src = dir.path().join("origem").join(name);
            if name == "um.wav" {
                std::fs::create_dir_all(src.parent().unwrap()).unwrap();
                std::fs::copy(music.join(name), &src).unwrap();
            } else {
                wav(&src, freq);
            }
            let mut b = WaveformBuilder::new(44100).unwrap();
            b.push(&vec![0.3; 44100 * 3]);
            ComposeTrack {
                meta: ExportTrack {
                    id,
                    title: format!("Faixa {id}"),
                    artist: "Artista".into(),
                    genre: "House".into(),
                    tempo_x100: 12800,
                    duration_secs: 3,
                    sample_rate: 44100,
                    cues: vec![
                        Cue {
                            slot: 1,
                            start_ms: 500,
                            comment: "Drop".into(),
                            ..Cue::default()
                        },
                        Cue {
                            slot: 0,
                            start_ms: 2000,
                            ..Cue::default()
                        },
                    ],
                    ..ExportTrack::default()
                },
                source: src,
                grid: BeatGrid {
                    offset_ms: 0,
                    beats: vec![Beat {
                        number: 1,
                        tempo_x100: 12800,
                        time_ms: 120,
                    }],
                },
                waveforms: b.finish().unwrap(),
                mp3_samples: None,
            }
        })
        .collect();
    let composed = compose(&ComposeInput {
        device_name: "SHOW".into(),
        created_date: "2026-12-08".into(),
        master_db_id: 1,
        tracks,
        playlists: vec![ExportPlaylist {
            id: 1,
            parent_id: 0,
            name: "Abertura".into(),
            is_folder: false,
            track_ids: vec![1, 2],
        }],
        reserved_paths: Vec::new(),
        volume_root: None,
        folder_items: std::collections::BTreeMap::default(),
    })
    .unwrap();
    let usb = dir.path().join("usb");
    for f in &composed.files {
        let p = usb.join(&f.path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, &f.bytes).unwrap();
    }
    for c in &composed.audio_copies {
        let p = usb.join(&c.to);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::copy(&c.from, p).unwrap();
    }
    (dir, conn, usb)
}

#[test]
#[allow(clippy::too_many_lines)]
fn imports_metadata_cues_grid_and_playlists_and_undoes() {
    let (dir, mut conn, usb) = fixture();
    let _keep = &dir;
    let before = files_of(&usb);

    let source = djpro_pendrive_guard::open_readonly(&usb).unwrap();
    let plan = djpro_device_import::build_plan(&conn, &source, false).unwrap();
    let s = plan.summary();
    assert_eq!((s.tracks, s.existing, s.new, s.no_audio), (2, 1, 1, 0));
    assert_eq!(s.cues_new, 2);
    assert_eq!(s.grids_new, 1);
    assert_eq!(s.new_samples, ["Artista — Faixa 2"]);
    assert_eq!(files_of(&usb), before, "a prévia não grava no pendrive");
    assert!(
        djpro_db::cues::list(&conn, djpro_core::ids::TrackId(1))
            .unwrap()
            .is_empty(),
        "a prévia não grava na biblioteca"
    );

    djpro_device_import::apply(&mut conn, &plan, 1_000).unwrap();
    assert_eq!(files_of(&usb), before, "aplicar não grava no pendrive");
    let cues = djpro_db::cues::list(&conn, djpro_core::ids::TrackId(1)).unwrap();
    assert_eq!(cues.len(), 2);
    assert!(cues.iter().any(|c| c.label.as_deref() == Some("Drop")));
    let row = djpro_db::export::tracks(&conn, None).unwrap().remove(0);
    assert_eq!(row.genre.as_deref(), Some("House"));
    assert_eq!(row.first_beat_ms.map(f64::round), Some(120.0));
    let lists = djpro_db::manual_playlists::list(&conn).unwrap();
    assert!(
        lists
            .iter()
            .any(|p| p.is_folder && p.name == "Rekordbox: SHOW")
    );
    let playlist = lists.iter().find(|p| p.name == "Abertura").unwrap();
    assert_eq!(playlist.count, 1, "só a faixa que já está na biblioteca");

    // Uma segunda prévia não acha mais nada a fazer nas faixas.
    let again = djpro_device_import::build_plan(&conn, &source, false)
        .unwrap()
        .summary();
    assert_eq!(
        (again.cues_new, again.fields_changed, again.grids_new),
        (0, 0, 0)
    );

    // O histórico desfaz (a última ação é a criação das playlists).
    let undone = djpro_db::edit::undo(&mut conn, 2_000).unwrap();
    assert!(undone.is_some());
}

#[test]
fn copies_new_tracks_into_the_library_then_imports_everything() {
    let (dir, mut conn, usb) = fixture();
    let before = files_of(&usb);
    let source = djpro_pendrive_guard::open_readonly(&usb).unwrap();
    let plan = djpro_device_import::build_plan(&conn, &source, false).unwrap();
    let s = plan.summary();
    assert_eq!((s.existing, s.new), (1, 1));
    assert!(s.new_bytes > 100_000, "{}", s.new_bytes);

    let report = djpro_device_import::copy_new(&mut conn, &source, &plan, 1_000).unwrap();
    assert_eq!((report.copied, report.already_there), (1, 0));
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let copied = dir.path().join("musicas/Rekordbox - SHOW/Artista/dois.wav");
    assert!(copied.is_file(), "a cópia vai para a pasta da biblioteca");
    assert_eq!(files_of(&usb), before, "copiar não altera o pendrive");
    let ops: i64 = conn
        .query_row(
            "SELECT count(*) FROM file_op WHERE op = 'create'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ops, 1, "uma cópia registrada no histórico");

    // Refeito o plano, a cópia já é uma faixa da biblioteca e entra com cues e playlists.
    let plan = djpro_device_import::build_plan(&conn, &source, false).unwrap();
    let s = plan.summary();
    assert_eq!((s.existing, s.new), (2, 0));
    djpro_device_import::apply(&mut conn, &plan, 2_000).unwrap();
    let rows = djpro_db::export::tracks(&conn, None).unwrap();
    assert_eq!(rows.len(), 2);
    let lists = djpro_db::manual_playlists::list(&conn).unwrap();
    assert_eq!(
        lists.iter().find(|p| p.name == "Abertura").unwrap().count,
        2
    );

    // Rodar de novo não copia nada: o arquivo igual já está lá.
    let again = djpro_device_import::copy_new(&mut conn, &source, &plan, 3_000).unwrap();
    assert_eq!((again.copied, again.already_there), (0, 0));
}
