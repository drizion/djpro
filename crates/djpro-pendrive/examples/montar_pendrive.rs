//! Monta, numa pasta **vazia**, a estrutura de um pendrive a partir de arquivos de áudio: detecta o
//! BPM, gera ondas e análise, compõe os dois bancos e copia os áudios. Depois lê tudo de volta.
//!
//! `cargo run --release -p djpro-pendrive --example montar_pendrive -- <pasta de saída> <áudio>...`
//!
//! Serve para olhar o resultado de perto (e abrir num Rekordbox de teste); **não** é o fluxo do
//! produto: o DJPro de verdade grava só numa cópia de trabalho e aplica no Pendrive DJPro com
//! backup (spec §14.2.8). A pasta de saída precisa estar vazia ou não existir.
#![allow(
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "ferramenta de diagnóstico: valores pequenos e saída para o terminal"
)]

use std::path::{Path, PathBuf};

use djpro_analysis::bpm::{self, BpmConfig};
use djpro_pendrive::{
    anlz::{AnlzFile, BeatGrid},
    compose::{ComposeInput, ComposeTrack, compose},
    model::{ExportPlaylist, ExportTrack},
    mp3,
    waveform::WaveformBuilder,
};

fn build_track(id: u32, path: &Path) -> ComposeTrack {
    let bytes = std::fs::read(path).expect("ler áudio");
    let mut builder: Option<WaveformBuilder> = None;
    let mut mono: Vec<f32> = Vec::new();
    let mut rate = 0;
    djpro_audio::decode_interleaved(path, |block, channels, sample_rate| {
        rate = sample_rate;
        builder
            .get_or_insert_with(|| WaveformBuilder::new(sample_rate).unwrap())
            .push_interleaved(block, channels);
        mono.extend(
            block
                .chunks(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
    })
    .expect("decodificar");
    let waveforms = builder.expect("áudio vazio").finish().unwrap();
    let duration_ms = u32::try_from(mono.len() as u64 * 1000 / u64::from(rate)).unwrap();
    let analysis = bpm::analyze(&mono, rate, &BpmConfig::default()).expect("BPM");
    let grid = BeatGrid::constant(analysis.bpm, analysis.first_beat_ms, duration_ms);
    let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("faixa");
    println!(
        "{name}: {:.2} BPM, tempo 1 em {:.0} ms, {} batidas",
        analysis.bpm,
        analysis.first_beat_ms,
        grid.beats.len()
    );
    ComposeTrack {
        meta: ExportTrack {
            id,
            title: name.to_owned(),
            tempo_x100: (analysis.bpm * 100.0).round() as u32,
            duration_secs: u16::try_from(duration_ms / 1000).unwrap_or(u16::MAX),
            sample_rate: rate,
            file_size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            date_added: "2026-12-06".into(),
            ..ExportTrack::default()
        },
        source: path.to_path_buf(),
        grid,
        waveforms,
        mp3_samples: mp3::scan(&bytes).map(|i| i.total_samples()),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let output = PathBuf::from(args.next().expect("pasta de saída"));
    let audio_files: Vec<PathBuf> = args.map(PathBuf::from).collect();
    assert!(!audio_files.is_empty(), "informe ao menos um áudio");
    if output.exists() {
        assert!(
            std::fs::read_dir(&output).unwrap().next().is_none(),
            "a pasta de saída precisa estar vazia"
        );
    }

    let tracks: Vec<ComposeTrack> = audio_files
        .iter()
        .zip(1_u32..)
        .map(|(p, id)| build_track(id, p))
        .collect();
    let ids = tracks.iter().map(|t| t.meta.id).collect();
    let composed = compose(&ComposeInput {
        device_name: "DJPRO".into(),
        created_date: "2026-12-06".into(),
        master_db_id: 1,
        tracks,
        playlists: vec![ExportPlaylist {
            id: 1,
            parent_id: 0,
            name: "DJPro".into(),
            is_folder: false,
            track_ids: ids,
        }],
        reserved_paths: Vec::new(),
        volume_root: None,
        folder_items: std::collections::BTreeMap::default(),
    })
    .expect("compor");

    for f in &composed.files {
        let dest = output.join(&f.path);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(&dest, &f.bytes).unwrap();
    }
    for c in &composed.audio_copies {
        let dest = output.join(&c.to);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::copy(&c.from, &dest).unwrap();
    }

    // Lê de volta o que foi gravado.
    let pdb = std::fs::read(output.join("PIONEER/rekordbox/export.pdb")).unwrap();
    let read_back = djpro_pendrive::pdb::library::read_export_pdb(&pdb).unwrap();
    println!(
        "export.pdb: {} faixas, {} playlists",
        read_back.tracks.len(),
        read_back.playlists.len()
    );
    let one = std::fs::read(output.join("PIONEER/rekordbox/exportLibrary.db")).unwrap();
    let read_back = djpro_pendrive::onelibrary::db::read_export_library(&one).unwrap();
    println!("exportLibrary.db: {} faixas", read_back.tracks.len());
    for t in &read_back.tracks {
        let dat = std::fs::read(output.join(t.analyze_path.trim_start_matches('/'))).unwrap();
        let anlz = AnlzFile::parse(&dat).unwrap();
        assert_eq!(anlz.audio_path().unwrap().as_deref(), Some(&*t.file_path));
        assert!(output.join(t.file_path.trim_start_matches('/')).is_file());
    }
    println!("ANLZ e áudios conferidos em {}", output.display());
}
