#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use super::*;
use crate::anlz::{Beat, BeatGrid};
use crate::compose::{ComposeInput, ComposeTrack, compose};
use crate::cues::Cue;
use crate::model::{ExportPlaylist, ExportTrack};
use crate::waveform::WaveformBuilder;

/// Pendrive na memória: caminho relativo → bytes.
#[derive(Clone, Default)]
struct Mem(BTreeMap<String, Vec<u8>>);

impl Volume for Mem {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn size(&mut self, path: &str) -> Option<u64> {
        self.0.get(path).map(|b| b.len() as u64)
    }
}

fn track(id: u32, name: &str) -> ComposeTrack {
    let mut b = WaveformBuilder::new(44100).unwrap();
    b.push(&vec![0.3; 44100 * 3]);
    ComposeTrack {
        meta: ExportTrack {
            id,
            title: format!("Faixa {id}"),
            artist: format!("Artista {}", id % 2),
            album: "Álbum".into(),
            genre: "House".into(),
            key: Some("Am".into()),
            tempo_x100: 13000,
            duration_secs: 3,
            sample_rate: 44100,
            file_size: 1000,
            date_added: "2026-12-01".into(),
            cues: vec![
                Cue {
                    slot: 1,
                    start_ms: 500,
                    ..Cue::default()
                },
                Cue {
                    slot: 0,
                    start_ms: 900,
                    ..Cue::default()
                },
            ],
            ..ExportTrack::default()
        },
        source: PathBuf::from(format!("/musicas/{name}")),
        grid: BeatGrid {
            offset_ms: 0,
            beats: (0..4)
                .map(|i| Beat {
                    number: u16::try_from(i % 4 + 1).unwrap(),
                    tempo_x100: 13000,
                    time_ms: 100 + i * 461,
                })
                .collect(),
        },
        waveforms: b.finish().unwrap(),
        mp3_samples: Some(44100 * 3),
    }
}

/// Monta um pendrive completo na memória, com áudios de mentira do tamanho declarado.
fn pendrive(names: &[&str]) -> Mem {
    let tracks: Vec<ComposeTrack> = names
        .iter()
        .zip(1_u32..)
        .map(|(n, i)| track(i, n))
        .collect();
    let ids = tracks.iter().map(|t| t.meta.id).collect();
    let composed = compose(&ComposeInput {
        device_name: "DJPRO".into(),
        created_date: "2026-12-06".into(),
        master_db_id: 7,
        tracks,
        playlists: vec![
            ExportPlaylist {
                id: 1,
                parent_id: 0,
                name: "Pasta".into(),
                is_folder: true,
                track_ids: vec![],
            },
            ExportPlaylist {
                id: 2,
                parent_id: 1,
                name: "Lista".into(),
                is_folder: false,
                track_ids: ids,
            },
        ],
        reserved_paths: Vec::new(),
        volume_root: None,
        device_settings: None,
    })
    .unwrap();
    let mut mem = Mem::default();
    for f in composed.files {
        mem.0.insert(f.path, f.bytes);
    }
    for c in composed.audio_copies {
        mem.0.insert(c.to, vec![0; 1000]);
    }
    mem
}

fn run(mem: &Mem) -> Report {
    validate(&mut mem.clone(), None)
}

fn assert_clean(r: &Report) {
    assert!(r.is_ok(), "{}", r.render(None));
}

fn anlz_paths(mem: &Mem) -> Vec<String> {
    mem.0
        .keys()
        .filter(|k| k.contains("USBANLZ"))
        .cloned()
        .collect()
}

#[test]
fn pendrive_gerado_pelo_djpro_passa_sem_erros() {
    let mem = pendrive(&["a.mp3", "b.mp3", "c.mp3"]);
    let r = run(&mem);
    assert_clean(&r);
    assert_eq!(r.stats.tracks, 3);
    assert_eq!(r.stats.anlz_files, 9);
    assert!(r.stats.pdb_pages > 1);
    assert_eq!(r.warnings(), 0, "{}", r.render(None));
}

#[test]
fn sem_banco_nenhum_reprova() {
    let r = run(&Mem::default());
    assert!(!r.is_ok());
}

#[test]
fn pdb_truncado_reprova() {
    let mut mem = pendrive(&["a.mp3"]);
    let pdb = mem.0.get_mut(PDB_PATH).unwrap();
    pdb.truncate(pdb.len() - 100);
    assert!(!run(&mem).is_ok());
}

#[test]
fn pdb_com_pagina_fora_do_arquivo_reprova() {
    let mut mem = pendrive(&["a.mp3"]);
    let pdb = mem.0.get_mut(PDB_PATH).unwrap();
    // Última página da primeira tabela (faixas) apontando para além do arquivo.
    pdb[28 + 12..28 + 16].copy_from_slice(&9999_u32.to_le_bytes());
    let r = run(&mem);
    assert!(!r.is_ok());
    assert!(r.findings.iter().any(|f| f.field == "cadeia de páginas"));
}

#[test]
fn pdb_com_tamanho_de_pagina_invalido_reprova() {
    let mut mem = pendrive(&["a.mp3"]);
    mem.0.get_mut(PDB_PATH).unwrap()[4..8].copy_from_slice(&1000_u32.to_le_bytes());
    assert!(!run(&mem).is_ok());
}

#[test]
fn audio_ausente_reprova() {
    let mut mem = pendrive(&["a.mp3", "b.mp3"]);
    let audio = mem
        .0
        .keys()
        .find(|k| k.starts_with("Contents/"))
        .cloned()
        .unwrap();
    mem.0.remove(&audio);
    let r = run(&mem);
    assert!(
        r.findings
            .iter()
            .any(|f| f.field == "áudio" && f.severity == Severity::Error)
    );
}

#[test]
fn analise_ausente_reprova_mas_2ex_so_avisa() {
    let mut mem = pendrive(&["a.mp3"]);
    let dat = anlz_paths(&mem)
        .into_iter()
        .find(|p| p.ends_with(".DAT"))
        .unwrap();
    let ex2 = dat.replace(".DAT", ".2EX");
    mem.0.remove(&ex2);
    let r = run(&mem);
    assert_clean(&r);
    assert!(r.warnings() > 0);
    mem.0.remove(&dat);
    assert!(!run(&mem).is_ok());
}

#[test]
fn anlz_com_tamanho_gravado_errado_reprova() {
    let mut mem = pendrive(&["a.mp3"]);
    let ext = anlz_paths(&mem)
        .into_iter()
        .find(|p| p.ends_with(".EXT"))
        .unwrap();
    let b = mem.0.get_mut(&ext).unwrap();
    b[8..12].copy_from_slice(&1_u32.to_be_bytes());
    let r = run(&mem);
    assert!(
        r.findings
            .iter()
            .any(|f| f.file == ext && f.field == "tamanho gravado")
    );
}

#[test]
fn anlz_com_secao_que_passa_do_fim_reprova() {
    let mut mem = pendrive(&["a.mp3"]);
    let dat = anlz_paths(&mem)
        .into_iter()
        .find(|p| p.ends_with(".DAT"))
        .unwrap();
    let b = mem.0.get_mut(&dat).unwrap();
    // Tamanho da primeira seção (PPTH) enorme.
    b[28 + 8..28 + 12].copy_from_slice(&0x00ff_ffff_u32.to_be_bytes());
    assert!(!run(&mem).is_ok());
}

#[test]
fn ppth_diferente_do_banco_reprova() {
    let mut mem = pendrive(&["a.mp3"]);
    let dat = anlz_paths(&mem)
        .into_iter()
        .find(|p| p.ends_with(".DAT"))
        .unwrap();
    let b = mem.0.get_mut(&dat).unwrap();
    // Primeira letra do caminho (UTF-16 BE depois de "/").
    let at = 28 + 16 + 2;
    b[at + 1] = b'X';
    let r = run(&mem);
    assert!(
        r.findings
            .iter()
            .any(|f| f.field.contains("caminho do áudio") && f.file == dat)
    );
}

#[test]
fn grade_fora_de_ordem_reprova() {
    let mut mem = pendrive(&["a.mp3"]);
    let dat = anlz_paths(&mem)
        .into_iter()
        .find(|p| p.ends_with(".DAT"))
        .unwrap();
    let b = mem.0.get_mut(&dat).unwrap();
    // PQTZ: depois do PPTH (28+30) e do PVBR (1620): cabeçalho 24, batida 1 a 8 bytes.
    let pqtz = b.windows(4).position(|w| w == b"PQTZ").unwrap();
    let first_beat = pqtz + 24;
    b[first_beat + 4..first_beat + 8].copy_from_slice(&900_000_u32.to_be_bytes());
    let r = run(&mem);
    assert!(r.findings.iter().any(|f| f.field.starts_with("seção PQTZ")));
}

#[test]
fn bancos_que_discordam_reprovam() {
    let mut mem = pendrive(&["a.mp3", "b.mp3"]);
    let outro = pendrive(&["a.mp3"]);
    mem.0.insert(
        ONE_LIBRARY_PATH.into(),
        outro.0.get(ONE_LIBRARY_PATH).unwrap().clone(),
    );
    let r = run(&mem);
    assert!(
        r.findings.iter().any(|f| f.file.contains("×")),
        "{}",
        r.render(None)
    );
}

#[test]
fn exportlibrary_ilegivel_reprova() {
    let mut mem = pendrive(&["a.mp3"]);
    mem.0.get_mut(ONE_LIBRARY_PATH).unwrap()[100] ^= 0xff;
    assert!(!run(&mem).is_ok());
}

#[test]
fn controle_igual_nao_acusa_nada() {
    let mem = pendrive(&["a.mp3", "b.mp3"]);
    let r = validate(&mut mem.clone(), Some(&mut mem.clone()));
    assert_clean(&r);
    assert!(r.with_control);
    assert_eq!(r.stats.control_matched, 2);
    assert_eq!(r.warnings(), 0, "{}", r.render(None));
}

#[test]
fn controle_sem_export_library_gera_aviso() {
    let mem = pendrive(&["a.mp3"]);
    let mut control = mem.clone();
    control.0.remove(ONE_LIBRARY_PATH);
    let r = validate(&mut mem.clone(), Some(&mut control));
    assert!(
        r.findings
            .iter()
            .any(|f| f.file == "controle:exportLibrary.db"),
        "{}",
        r.render(None)
    );
    assert!(r.is_ok(), "controle ausente não reprova");
}

#[test]
fn controle_com_secao_a_menos_gera_aviso() {
    let mem = pendrive(&["a.mp3"]);
    let mut control = mem.clone();
    let ex2 = anlz_paths(&control)
        .into_iter()
        .find(|p| p.ends_with(".2EX"))
        .unwrap();
    // O controle não tem a seção PWVC: remonta o `.2EX` sem ela.
    let mut file = crate::anlz::AnlzFile::parse(&control.0[&ex2]).unwrap();
    file.sections.retain(|s| &s.fourcc != b"PWVC");
    control.0.insert(ex2, file.build());
    let r = validate(&mut mem.clone(), Some(&mut control));
    assert!(
        r.findings.iter().any(|f| f.field == "sequência de seções"),
        "{}",
        r.render(None)
    );
}

#[test]
fn relatorio_traz_arquivo_campo_esperado_e_encontrado() {
    let mut mem = pendrive(&["a.mp3"]);
    mem.0.get_mut(PDB_PATH).unwrap()[4..8].copy_from_slice(&1000_u32.to_le_bytes());
    let text = run(&mem).render(Some(5));
    assert!(text.contains("esperado") && text.contains("encontrado") && text.contains("REPROVADO"));
}

/// Fuzz determinístico: nenhum byte alterado pode derrubar o validador, e uma alteração na
/// moldura dos arquivos de análise nunca passa em silêncio.
#[test]
fn fuzz_nao_derruba_o_validador() {
    let base = pendrive(&["a.mp3", "b.mp3"]);
    let paths: Vec<String> = base
        .0
        .keys()
        .filter(|k| k.ends_with(".pdb") || k.contains("USBANLZ"))
        .cloned()
        .collect();
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..120 {
        let mut mem = base.clone();
        let p = &paths[usize::try_from(next()).unwrap() % paths.len()];
        let b = mem.0.get_mut(p).unwrap();
        for _ in 0..=(next() % 3) {
            let at = usize::try_from(next()).unwrap() % b.len();
            b[at] = u8::try_from(next() & 0xff).unwrap();
        }
        if next() % 8 == 0 {
            let to = usize::try_from(next()).unwrap() % b.len();
            b.truncate(to);
        }
        let _ = run(&mem);
    }
}

#[test]
fn byte_alterado_no_cabecalho_do_anlz_sempre_aparece() {
    let base = pendrive(&["a.mp3"]);
    let ext = anlz_paths(&base)
        .into_iter()
        .find(|p| p.ends_with(".EXT"))
        .unwrap();
    // Assinatura e tamanho do arquivo, um byte por vez.
    for at in [0, 1, 2, 3, 8, 9, 10, 11] {
        let mut mem = base.clone();
        mem.0.get_mut(&ext).unwrap()[at] ^= 0x55;
        let r = run(&mem);
        assert!(!r.is_ok(), "byte {at} passou em silêncio");
    }
}

/// Faixa de 8 blocos de 16 s (32 batidas a 120 BPM) com energia que sobe e desce.
fn track_with_structure() -> ComposeTrack {
    let mut t = track(1, "a.mp3");
    let mut b = WaveformBuilder::new(44100).unwrap();
    for level in [0.05_f32, 0.05, 0.2, 0.2, 0.6, 0.6, 0.05, 0.05] {
        // Uma onda quadrada simples: o nível muda a amplitude de todas as bandas.
        let block: Vec<f32> = (0..44100 * 16)
            .map(|i| if (i / 50) % 2 == 0 { level } else { -level })
            .collect();
        b.push(&block);
    }
    t.waveforms = b.finish().unwrap();
    t.grid = BeatGrid::constant(120.0, 0.0, 128_000);
    t.meta.duration_secs = 128;
    t.meta.cues.clear();
    t.mp3_samples = None;
    t
}

fn pendrive_with(t: ComposeTrack, options: &crate::compose::ComposeOptions) -> Mem {
    let composed = crate::compose::compose_with(
        &ComposeInput {
            device_name: "DJPRO".into(),
            created_date: "2026-12-06".into(),
            master_db_id: 7,
            tracks: vec![t],
            playlists: Vec::new(),
            reserved_paths: Vec::new(),
            volume_root: None,
            device_settings: None,
        },
        options,
    )
    .unwrap();
    let mut mem = Mem::default();
    for f in composed.files {
        mem.0.insert(f.path, f.bytes);
    }
    for c in composed.audio_copies {
        mem.0.insert(c.to, vec![0; 1000]);
    }
    mem
}

fn phrases_of(mem: &Mem) -> Option<crate::phrases::SongStructure> {
    let ext = anlz_paths(mem)
        .into_iter()
        .find(|p| p.ends_with(".EXT"))
        .unwrap();
    let file = crate::anlz::AnlzFile::parse(&mem.0[&ext]).unwrap();
    file.section(b"PSSI")
        .map(|s| crate::phrases::SongStructure::from_section(s).unwrap())
}

#[test]
fn frases_nao_sao_gravadas_por_padrao() {
    let mem = pendrive_with(
        track_with_structure(),
        &crate::compose::ComposeOptions::default(),
    );
    assert!(phrases_of(&mem).is_none());
    assert_clean(&run(&mem));
}

#[test]
fn frases_gravadas_passam_no_validador_com_e_sem_embaralhar() {
    for masked in [true, false] {
        let mem = pendrive_with(
            track_with_structure(),
            &crate::compose::ComposeOptions {
                phrases: Some(crate::compose::PhraseOptions { masked }),
                ..Default::default()
            },
        );
        let st = phrases_of(&mem).unwrap();
        let kinds: Vec<u16> = st.entries.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, vec![1, 2, 5, 6], "masked={masked}");
        assert_clean(&run(&mem));
    }
}

#[test]
fn frases_com_batida_fora_de_ordem_sao_erro() {
    let mem = pendrive_with(
        track_with_structure(),
        &crate::compose::ComposeOptions {
            phrases: Some(crate::compose::PhraseOptions::default()),
            ..Default::default()
        },
    );
    let ext = anlz_paths(&mem)
        .into_iter()
        .find(|p| p.ends_with(".EXT"))
        .unwrap();
    let mut file = crate::anlz::AnlzFile::parse(&mem.0[&ext]).unwrap();
    let mut st = phrases_of(&mem).unwrap();
    st.entries[1].beat = st.entries[2].beat + 1;
    let at = file
        .sections
        .iter()
        .position(|s| &s.fourcc == b"PSSI")
        .unwrap();
    file.sections[at] = st.to_section(true);
    let mut bad = mem.clone();
    bad.0.insert(ext, file.build());
    assert!(!run(&bad).is_ok());
}

#[test]
fn grade_variavel_e_tabela_vbr_passam_no_validador() {
    use crate::tempo_map::{TempoSegment, variable_grid};
    let mut t = track_with_structure();
    t.grid = variable_grid(
        &[
            TempoSegment {
                start_ms: 0.0,
                bpm: 120.0,
            },
            TempoSegment {
                start_ms: 20_000.0,
                bpm: 128.0,
            },
        ],
        0.0,
        64_000,
    )
    .unwrap();
    let id = t.meta.id;
    let frames: Vec<u32> = (0..1000).map(|i| 100 + i * 417).collect();
    let mut options = crate::compose::ComposeOptions::default();
    options.vbr_seek.insert(
        id,
        crate::vbr::VbrSeekTable::from_frame_offsets(&frames, 1152).unwrap(),
    );
    let mem = pendrive_with(t, &options);
    assert_clean(&run(&mem));
    let dat = anlz_paths(&mem)
        .into_iter()
        .find(|p| p.ends_with(".DAT"))
        .unwrap();
    let file = crate::anlz::AnlzFile::parse(&mem.0[&dat]).unwrap();
    let pvbr = file.section(b"PVBR").unwrap();
    assert_eq!(pvbr.payload.len(), 1604);
    assert_eq!(&pvbr.payload[..4], &100u32.to_be_bytes());
    let tempos: std::collections::BTreeSet<u16> = file
        .beat_grid()
        .unwrap()
        .unwrap()
        .beats
        .iter()
        .map(|b| b.tempo_x100)
        .collect();
    assert_eq!(tempos.into_iter().collect::<Vec<_>>(), [12000, 12800]);
}
