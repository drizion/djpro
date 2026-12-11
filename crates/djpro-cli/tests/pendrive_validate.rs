//! `djpro pendrive-validate` de ponta a ponta: pendrive montado pelo compositor passa; o mesmo
//! pendrive com o `export.pdb` corrompido é reprovado (código de saída diferente de zero).

#![allow(clippy::unwrap_used)]

use std::{path::Path, process::Command};

use djpro_pendrive::{
    anlz::{Beat, BeatGrid},
    compose::{ComposeInput, ComposeTrack, compose},
    model::{ExportPlaylist, ExportTrack},
    waveform::WaveformBuilder,
};

fn montar(raiz: &Path) {
    let mut b = WaveformBuilder::new(44100).unwrap();
    b.push(&vec![0.3; 44100 * 3]);
    let faixa = ComposeTrack {
        meta: ExportTrack {
            id: 1,
            title: "Faixa".into(),
            artist: "Artista".into(),
            tempo_x100: 12800,
            duration_secs: 3,
            sample_rate: 44100,
            file_size: 500,
            date_added: "2026-12-01".into(),
            ..ExportTrack::default()
        },
        source: "/origem/um.mp3".into(),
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
    };
    let c = compose(&ComposeInput {
        device_name: "DJPRO".into(),
        created_date: "2026-12-06".into(),
        master_db_id: 1,
        tracks: vec![faixa],
        playlists: vec![ExportPlaylist {
            id: 1,
            parent_id: 0,
            name: "Lista".into(),
            is_folder: false,
            track_ids: vec![1],
        }],
        reserved_paths: Vec::new(),
        volume_root: None,
        folder_items: std::collections::BTreeMap::default(),
    })
    .unwrap();
    for f in c.files {
        let p = raiz.join(&f.path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, f.bytes).unwrap();
    }
    for a in c.audio_copies {
        let p = raiz.join(&a.to);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![0_u8; 500]).unwrap();
    }
}

fn validar(raiz: &Path) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_djpro"))
        .args(["pendrive-validate", raiz.to_str().unwrap()])
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn aprova_o_pendrive_do_djpro_e_reprova_o_corrompido() {
    let dir = tempfile::tempdir().unwrap();
    montar(dir.path());
    let (ok, texto) = validar(dir.path());
    assert!(ok, "{texto}");
    assert!(texto.contains("Aprovado"), "{texto}");

    let pdb = dir.path().join("PIONEER/rekordbox/export.pdb");
    let mut bytes = std::fs::read(&pdb).unwrap();
    bytes[4..8].copy_from_slice(&1000_u32.to_le_bytes());
    std::fs::write(&pdb, bytes).unwrap();
    let (ok, texto) = validar(dir.path());
    assert!(!ok);
    assert!(
        texto.contains("REPROVADO") && texto.contains("esperado"),
        "{texto}"
    );
}
