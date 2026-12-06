//! Ondas geradas pelo DJPro contra as que o Rekordbox gravou para o **mesmo áudio**.
//!
//! Precisa de duas variáveis: `DJPRO_PENDRIVE_BACKUP` (pasta que contém `PIONEER/`) e
//! `DJPRO_PENDRIVE_AUDIO` (pasta com as faixas copiadas e um `manifesto.tsv`: nome do arquivo,
//! tabulação, caminho do `ANLZ0000.DAT` dentro do pendrive). Sem elas o teste passa sem fazer nada.

#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::cast_precision_loss)]

use std::path::PathBuf;

use djpro_pendrive::{anlz::AnlzFile, waveform::WaveformBuilder};

fn ler(path: &std::path::Path) -> AnlzFile {
    AnlzFile::parse(&std::fs::read(path).unwrap()).unwrap()
}

/// Fração de entradas iguais, com `campo` extraindo o(s) valor(es) de cada entrada.
fn iguais(real: &[u8], novo: &[u8], passo: usize, campo: impl Fn(&[u8]) -> Vec<i32>) -> f64 {
    assert_eq!(real.len(), novo.len(), "tamanhos diferentes");
    let (mut igual, mut total) = (0_usize, 0_usize);
    for (r, n) in real.chunks_exact(passo).zip(novo.chunks_exact(passo)) {
        for (a, b) in campo(r).iter().zip(campo(n)) {
            total += 1;
            igual += usize::from(*a == b);
        }
    }
    igual as f64 / total.max(1) as f64
}

#[test]
fn ondas_do_djpro_batem_com_as_do_rekordbox_no_mesmo_audio() {
    let (Some(backup), Some(audio)) = (
        std::env::var_os("DJPRO_PENDRIVE_BACKUP"),
        std::env::var_os("DJPRO_PENDRIVE_AUDIO"),
    ) else {
        println!("DJPRO_PENDRIVE_BACKUP/DJPRO_PENDRIVE_AUDIO não definidas: teste ignorado");
        return;
    };
    let (backup, audio) = (PathBuf::from(backup), PathBuf::from(audio));
    let manifesto = std::fs::read_to_string(audio.join("manifesto.tsv")).unwrap();

    let u16s = |c: &[u8]| u16::from_be_bytes([c[0], c[1]]);
    let mut faixas = 0;
    for linha in manifesto.lines() {
        let (nome, anlz) = linha.split_once('\t').unwrap();
        let dat_path = backup.join(anlz.trim_start_matches('/'));
        let (ext, ex2) = (
            ler(&dat_path.with_extension("EXT")),
            ler(&dat_path.with_extension("2EX")),
        );
        let dat = ler(&dat_path);
        let payload = |f: &AnlzFile, tag: &[u8; 4]| f.section(tag).unwrap().payload.clone();

        let mut builder: Option<WaveformBuilder> = None;
        djpro_audio::decode_interleaved(&audio.join(nome), |bloco, canais, taxa| {
            builder
                .get_or_insert_with(|| WaveformBuilder::new(taxa).unwrap())
                .push_interleaved(bloco, canais);
        })
        .unwrap();
        let w = builder.unwrap().finish().unwrap();

        let medidas = [
            (
                "PWV3 altura",
                iguais(&payload(&ext, b"PWV3"), &w.pwv3, 1, |c| {
                    vec![i32::from(c[0] & 31)]
                }),
            ),
            (
                "PWV3 cor",
                iguais(&payload(&ext, b"PWV3"), &w.pwv3, 1, |c| {
                    vec![i32::from(c[0] >> 5)]
                }),
            ),
            (
                "PWV5",
                iguais(&payload(&ext, b"PWV5"), &w.pwv5, 2, |c| {
                    vec![i32::from(u16s(c))]
                }),
            ),
            (
                "PWV4",
                iguais(&payload(&ext, b"PWV4"), &w.pwv4, 1, |c| {
                    vec![i32::from(c[0])]
                }),
            ),
            (
                "PWV7",
                iguais(&payload(&ex2, b"PWV7"), &w.pwv7, 1, |c| {
                    vec![i32::from(c[0])]
                }),
            ),
            (
                "PWV6",
                iguais(&payload(&ex2, b"PWV6"), &w.pwv6, 1, |c| {
                    vec![i32::from(c[0])]
                }),
            ),
            (
                "PWAV",
                iguais(&payload(&dat, b"PWAV"), &w.pwav, 1, |c| {
                    vec![i32::from(c[0])]
                }),
            ),
            (
                "PWV2",
                iguais(&payload(&dat, b"PWV2"), &w.pwv2, 1, |c| {
                    vec![i32::from(c[0])]
                }),
            ),
        ];
        let linha: Vec<String> = medidas
            .iter()
            .map(|(n, f)| format!("{n} {:.1}%", f * 100.0))
            .collect();
        println!("{}: {}", &nome[..nome.len().min(40)], linha.join(", "));
        for (secao, fracao) in medidas {
            assert!(
                fracao >= 0.99,
                "{nome}: {secao} só {:.2}% igual",
                fracao * 100.0
            );
        }
        let real_c: Vec<u16> = payload(&ex2, b"PWVC").chunks(2).map(u16s).collect();
        assert_eq!(real_c, w.pwvc, "{nome}: PWVC");

        // Total de amostras do MP3 (última palavra do PVBR real).
        let pvbr = payload(&dat, b"PVBR");
        let real_amostras = u32::from_be_bytes(pvbr[1600..1604].try_into().unwrap());
        let info = djpro_pendrive::mp3::scan(&std::fs::read(audio.join(nome)).unwrap()).unwrap();
        assert!(!info.variable_bitrate && !info.bitrate_changes, "{nome}");
        assert_eq!(real_amostras, info.total_samples(), "{nome}: PVBR");
        faixas += 1;
    }
    assert!(faixas > 0);
}
