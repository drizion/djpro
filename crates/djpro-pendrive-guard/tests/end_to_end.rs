//! Do catálogo ao pendrive: prepara um pendrive novo, compõe a biblioteca com `djpro-pendrive`,
//! aplica e relê os bancos gravados. Usa só pastas temporárias.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use djpro_pendrive::{
    anlz::{Beat, BeatGrid},
    compose::{ComposeInput, ComposeTrack, compose},
    model::{ExportPlaylist, ExportTrack},
    waveform::WaveformBuilder,
};
use djpro_pendrive_guard::{
    FileSystem, PendriveKey, open, prepare,
    sync::{ApplyOptions, Desired, DesiredCopy, DesiredFile, apply, plan, restore},
};

fn track(id: u32, source: &Path) -> ComposeTrack {
    let mut builder = WaveformBuilder::new(44100).unwrap();
    builder.push(&vec![0.3; 44100 * 3]);
    ComposeTrack {
        meta: ExportTrack {
            id,
            title: format!("Faixa {id}"),
            artist: "Artista".into(),
            tempo_x100: 13000,
            duration_secs: 3,
            sample_rate: 44100,
            ..ExportTrack::default()
        },
        source: source.to_path_buf(),
        grid: BeatGrid {
            offset_ms: 0,
            beats: vec![Beat {
                number: 1,
                tempo_x100: 13000,
                time_ms: 100,
            }],
        },
        waveforms: builder.finish().unwrap(),
        mp3_samples: None,
    }
}

fn desired(tracks: Vec<ComposeTrack>) -> Desired {
    let ids = tracks.iter().map(|t| t.meta.id).collect();
    let composed = compose(&ComposeInput {
        device_name: "DJPRO".into(),
        created_date: "2026-12-07".into(),
        master_db_id: 1,
        tracks,
        playlists: vec![ExportPlaylist {
            id: 1,
            parent_id: 0,
            name: "Lista".into(),
            is_folder: false,
            track_ids: ids,
        }],
        reserved_paths: Vec::new(),
        volume_root: None,
        folder_items: std::collections::BTreeMap::default(),
    })
    .unwrap();
    Desired {
        files: composed
            .files
            .into_iter()
            .map(|f| DesiredFile {
                path: f.path,
                bytes: f.bytes,
            })
            .collect(),
        copies: composed
            .audio_copies
            .into_iter()
            .map(|c| DesiredCopy {
                from: c.from,
                to: c.to,
            })
            .collect(),
    }
}

#[test]
fn compose_prepare_apply_and_read_back() {
    let key = PendriveKey::from_bytes([5; 32]);
    let pen = tempfile::tempdir().unwrap();
    let backups = tempfile::tempdir().unwrap();
    let audio = tempfile::tempdir().unwrap();
    std::fs::write(audio.path().join("um.mp3"), b"audio um").unwrap();
    std::fs::write(audio.path().join("dois.mp3"), b"audio dois").unwrap();

    prepare(pen.path(), &FileSystem::ExFat, &key, "0.1.6", "2026-12-07").unwrap();
    let wanted = desired(vec![
        track(1, &audio.path().join("um.mp3")),
        track(2, &audio.path().join("dois.mp3")),
    ]);
    let preview = plan(pen.path(), &key, &FileSystem::ExFat, &wanted, None).unwrap();
    // 2 áudios + 6 análises + 2 bancos.
    assert_eq!(preview.changes.len(), 10);

    let applied = apply(
        pen.path(),
        &key,
        &preview,
        &ApplyOptions {
            stamp: "2026-12-07T10-00-00",
            backup_root: backups.path(),
        },
    )
    .unwrap();
    assert_eq!(applied.added.len(), 10);
    open(pen.path(), &key).unwrap();

    // Os bancos gravados no pendrive leem de volta com os mesmos caminhos de áudio.
    let pdb = std::fs::read(pen.path().join("PIONEER/rekordbox/export.pdb")).unwrap();
    let read = djpro_pendrive::pdb::library::read_export_pdb(&pdb)
        .unwrap()
        .to_export_library();
    assert_eq!(read.tracks.len(), 2);
    for t in &read.tracks {
        assert!(
            pen.path()
                .join(t.file_path.trim_start_matches('/'))
                .is_file()
        );
        assert!(
            pen.path()
                .join(t.analyze_path.trim_start_matches('/'))
                .is_file()
        );
    }

    // Tirar uma faixa e aplicar de novo: o áudio e a análise dela vão para a lixeira do DJPro.
    let smaller = desired(vec![track(1, &audio.path().join("um.mp3"))]);
    let second = plan(pen.path(), &key, &FileSystem::ExFat, &smaller, None).unwrap();
    assert_eq!(second.trash.len(), 4); // áudio + DAT/EXT/2EX
    let applied = apply(
        pen.path(),
        &key,
        &second,
        &ApplyOptions {
            stamp: "2026-12-07T11-00-00",
            backup_root: backups.path(),
        },
    )
    .unwrap();
    assert!(!pen.path().join("Contents/Artista/dois.mp3").exists());
    assert!(
        pen.path()
            .join(".djpro/trash/2026-12-07T11-00-00/Contents/Artista/dois.mp3")
            .is_file()
    );

    // Desfazer devolve a segunda faixa.
    restore(pen.path(), &key, &applied.backup_dir).unwrap();
    assert!(pen.path().join("Contents/Artista/dois.mp3").is_file());
    let pdb = std::fs::read(pen.path().join("PIONEER/rekordbox/export.pdb")).unwrap();
    assert_eq!(
        djpro_pendrive::pdb::library::read_export_pdb(&pdb)
            .unwrap()
            .tracks
            .len(),
        2
    );
}
