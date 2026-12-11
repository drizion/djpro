//! `djpro pendrive-import` de ponta a ponta: um pendrive montado pelo compositor, uma biblioteca
//! escaneada e a prévia dizendo o que já existe e o que é novo, sem gravar nada.

#![allow(clippy::unwrap_used)]

use std::{path::Path, process::Command};

use djpro_pendrive::{
    anlz::{Beat, BeatGrid},
    compose::{ComposeInput, ComposeTrack, compose},
    cues::Cue,
    model::{ExportPlaylist, ExportTrack},
    waveform::WaveformBuilder,
};

fn wav(path: &Path, secs: u32, freq: f32) {
    let rate = 44_100_u32;
    let n = rate * secs;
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

fn djpro(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_djpro"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
#[allow(clippy::too_many_lines)]
fn preview_then_apply_writes_only_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("musicas");
    wav(&music.join("um.wav"), 3, 440.0);
    let ws = dir.path().join("lib.djpro");
    djpro(&[
        "init",
        ws.to_str().unwrap(),
        "--source",
        music.to_str().unwrap(),
    ]);
    djpro(&["scan", ws.to_str().unwrap()]);

    // O pendrive tem a cópia de `um.wav` (já existe) e uma faixa que a biblioteca não tem.
    let tracks: Vec<ComposeTrack> = [("um.wav", 440.0, 1_u32), ("dois.wav", 880.0, 2)]
        .into_iter()
        .map(|(name, freq, id)| {
            let src = dir.path().join("origem").join(name);
            if name == "um.wav" {
                std::fs::create_dir_all(src.parent().unwrap()).unwrap();
                std::fs::copy(music.join(name), &src).unwrap();
            } else {
                wav(&src, 3, freq);
            }
            let mut b = WaveformBuilder::new(44100).unwrap();
            b.push(&vec![0.3; 44100 * 3]);
            ComposeTrack {
                meta: ExportTrack {
                    id,
                    title: format!("Faixa {id}"),
                    artist: "Artista".into(),
                    tempo_x100: 12800,
                    duration_secs: 3,
                    sample_rate: 44100,
                    cues: vec![Cue {
                        slot: 1,
                        start_ms: 500,
                        ..Cue::default()
                    }],
                    ..ExportTrack::default()
                },
                source: src,
                grid: BeatGrid {
                    offset_ms: 0,
                    beats: vec![Beat {
                        number: 1,
                        tempo_x100: 12800,
                        time_ms: 100,
                    }],
                },
                waveforms: b.finish().unwrap(),
                mp3_samples: None,
            }
        })
        .collect();
    let composed = compose(&ComposeInput {
        device_name: "TESTE".into(),
        created_date: "2026-12-08".into(),
        master_db_id: 1,
        tracks,
        playlists: vec![ExportPlaylist {
            id: 1,
            parent_id: 0,
            name: "Lista".into(),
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
    let snapshot = |root: &Path| {
        let mut v: Vec<_> = walk(root);
        v.sort();
        v
    };
    let before = snapshot(&usb);

    let text = djpro(&[
        "pendrive-import",
        ws.to_str().unwrap(),
        usb.to_str().unwrap(),
    ]);
    assert!(text.contains("2 faixas"), "{text}");
    assert!(
        text.contains("Já estão na biblioteca 1 · novas 1"),
        "{text}"
    );
    assert!(text.contains("1 cues novos"), "{text}");
    assert!(text.contains("Nada foi gravado"), "{text}");
    assert_eq!(snapshot(&usb), before, "o pendrive não pode mudar");

    let done = djpro(&[
        "pendrive-import",
        ws.to_str().unwrap(),
        usb.to_str().unwrap(),
        "--apply",
        "--copy-new",
    ]);
    assert!(
        done.contains("Faixas novas copiadas para a biblioteca: 1"),
        "{done}"
    );
    assert!(done.contains("Importado na biblioteca do DJPro"), "{done}");
    assert!(music.join("Rekordbox - TESTE/Artista/dois.wav").is_file());
    let again = djpro(&[
        "pendrive-import",
        ws.to_str().unwrap(),
        usb.to_str().unwrap(),
    ]);
    assert!(again.contains("0 cues novos"), "{again}");
    assert!(
        again.contains("Já estão na biblioteca 2 · novas 0"),
        "{again}"
    );
    assert_eq!(snapshot(&usb), before, "o pendrive não pode mudar");
}

fn walk(dir: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let md = e.metadata().unwrap();
        if md.is_dir() {
            out.extend(walk(&e.path()));
        } else {
            out.push((e.path().display().to_string(), md.len()));
        }
    }
    out
}
