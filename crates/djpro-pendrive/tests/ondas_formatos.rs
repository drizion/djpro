//! Regressão das ondas para WAV, FLAC e taxas de 44,1, 48 e 96 kHz (issue #88, lacuna G10).
//!
//! Não precisa de dado do Rekordbox: usa três FLACs sintéticos pequenos (`tests/fixtures/ondas/`,
//! o mesmo sinal de 2 s em cada taxa) e confere o que **tem** de valer em qualquer formato:
//!
//! - o número de entradas de cada onda (`PWV3`, `PWV5`, `PWV7` com 150 por segundo, prévias fixas);
//! - o mesmo PCM dá a mesma onda em WAV (16 e 24 bits) e em FLAC, bit a bit;
//! - o mesmo sinal em taxas diferentes dá ondas parecidas (a duração, não a taxa, decide o desenho).
//!
//! A comparação byte a byte com uma exportação real do Rekordbox para WAV/FLAC/48/96 kHz continua
//! pendente de dado real (teste de aparelho em 14/12): veja `ondas_reais.rs`.

#![allow(
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::path::PathBuf;

use djpro_pendrive::waveform::{
    DETAIL_PER_SEC, OVERVIEW_COLUMNS, PWAV_COLUMNS, PWV2_COLUMNS, WaveformBuilder, Waveforms,
};

fn fixture(nome: &str) -> Vec<u8> {
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/ondas")
        .join(nome);
    std::fs::read(caminho).unwrap()
}

/// Decodifica pelo mesmo caminho do app e devolve (amostras intercaladas, canais, taxa).
fn decodificar(bytes: &[u8], extensao: &str) -> (Vec<f32>, usize, u32) {
    let (mut pcm, mut canais_vistos) = (Vec::new(), 0);
    let taxa = djpro_audio::decode_interleaved_bytes(
        bytes.to_vec(),
        Some(extensao),
        |bloco, canais, _| {
            canais_vistos = canais;
            pcm.extend_from_slice(bloco);
        },
    )
    .unwrap();
    (pcm, canais_vistos, taxa)
}

fn ondas(pcm: &[f32], canais: usize, taxa: u32) -> Waveforms {
    let mut builder = WaveformBuilder::new(taxa).unwrap();
    builder.push_interleaved(pcm, canais);
    builder.finish().unwrap()
}

/// WAV PCM com `bits` por amostra (16 ou 24), a partir de amostras de −1 a 1.
fn wav(pcm: &[f32], canais: usize, taxa: u32, bits: u16) -> Vec<u8> {
    let bytes_amostra = usize::from(bits / 8);
    let dados = pcm.len() * bytes_amostra;
    let mut out = Vec::with_capacity(44 + dados);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + dados as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&(canais as u16).to_le_bytes());
    out.extend_from_slice(&taxa.to_le_bytes());
    out.extend_from_slice(&(taxa * canais as u32 * bytes_amostra as u32).to_le_bytes());
    out.extend_from_slice(&((canais * bytes_amostra) as u16).to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(dados as u32).to_le_bytes());
    for &s in pcm {
        // As amostras vieram de 16 bits (÷32768), então o valor inteiro é exato em 16 e em 24 bits.
        let inteiro = (f64::from(s) * 32768.0).round() as i32;
        if bits == 16 {
            out.extend_from_slice(&(inteiro as i16).to_le_bytes());
        } else {
            out.extend_from_slice(&(inteiro * 256).to_le_bytes()[..3]);
        }
    }
    out
}

fn conferir_tamanhos(w: &Waveforms, quadros: usize, taxa: u32, rotulo: &str) {
    let entradas = (quadros as f64 * f64::from(DETAIL_PER_SEC) / f64::from(taxa)).ceil() as usize;
    assert_eq!(w.pwv3.len(), entradas, "{rotulo}: PWV3");
    assert_eq!(w.pwv5.len(), entradas * 2, "{rotulo}: PWV5");
    assert_eq!(w.pwv7.len(), entradas * 3, "{rotulo}: PWV7");
    assert_eq!(w.pwav.len(), PWAV_COLUMNS, "{rotulo}: PWAV");
    assert_eq!(w.pwv2.len(), PWV2_COLUMNS, "{rotulo}: PWV2");
    assert_eq!(w.pwv4.len(), OVERVIEW_COLUMNS * 6, "{rotulo}: PWV4");
    assert_eq!(w.pwv6.len(), OVERVIEW_COLUMNS * 3, "{rotulo}: PWV6");
    assert!(w.pwvc.iter().all(|&g| g > 0), "{rotulo}: PWVC");
}

const TAXAS: [u32; 3] = [44_100, 48_000, 96_000];

#[test]
fn flac_em_44_48_e_96_khz_tem_o_numero_certo_de_entradas() {
    for taxa in TAXAS {
        let (pcm, canais, taxa_lida) =
            decodificar(&fixture(&format!("sintetico_{taxa}.flac")), "flac");
        assert_eq!((canais, taxa_lida), (2, taxa));
        let quadros = pcm.len() / canais;
        assert_eq!(quadros, taxa as usize * 2, "2 s exatos");
        let w = ondas(&pcm, canais, taxa);
        conferir_tamanhos(&w, quadros, taxa, &format!("FLAC {taxa}"));
        assert_eq!(w.detail_len(), 300, "2 s × 150/s");
    }
}

#[test]
fn wav_16_e_24_bits_dao_a_mesma_onda_do_flac() {
    for taxa in TAXAS {
        let (pcm, canais, _) = decodificar(&fixture(&format!("sintetico_{taxa}.flac")), "flac");
        let do_flac = ondas(&pcm, canais, taxa);
        for bits in [16, 24] {
            let (pcm_wav, canais_wav, taxa_wav) =
                decodificar(&wav(&pcm, canais, taxa, bits), "wav");
            assert_eq!((canais_wav, taxa_wav), (canais, taxa));
            let do_wav = ondas(&pcm_wav, canais_wav, taxa_wav);
            for (nome, a, b) in [
                ("PWAV", &do_flac.pwav, &do_wav.pwav),
                ("PWV2", &do_flac.pwv2, &do_wav.pwv2),
                ("PWV3", &do_flac.pwv3, &do_wav.pwv3),
                ("PWV4", &do_flac.pwv4, &do_wav.pwv4),
                ("PWV5", &do_flac.pwv5, &do_wav.pwv5),
                ("PWV6", &do_flac.pwv6, &do_wav.pwv6),
                ("PWV7", &do_flac.pwv7, &do_wav.pwv7),
            ] {
                assert_eq!(a, b, "{taxa} Hz, WAV {bits} bits: {nome} difere do FLAC");
            }
            assert_eq!(do_flac.pwvc, do_wav.pwvc, "{taxa} Hz, WAV {bits}: PWVC");
        }
    }
}

#[test]
fn mesmo_sinal_em_taxas_diferentes_da_onda_parecida() {
    let por_taxa: Vec<Waveforms> = TAXAS
        .iter()
        .map(|taxa| {
            let (pcm, canais, _) = decodificar(&fixture(&format!("sintetico_{taxa}.flac")), "flac");
            ondas(&pcm, canais, *taxa)
        })
        .collect();
    let referencia = &por_taxa[0];
    for (taxa, w) in TAXAS.iter().zip(&por_taxa).skip(1) {
        // Altura (5 bits baixos do PWV3) e prévia azul: mesmo desenho, com folga de filtros e arredondamento.
        let media_dif = |a: &[u8], b: &[u8], mascara: u8| {
            assert_eq!(a.len(), b.len(), "{taxa} Hz: tamanhos");
            let soma: u32 = a
                .iter()
                .zip(b)
                .map(|(x, y)| u32::from((x & mascara).abs_diff(y & mascara)))
                .sum();
            f64::from(soma) / a.len() as f64
        };
        let altura = media_dif(&referencia.pwv3, &w.pwv3, 31);
        let previa = media_dif(&referencia.pwav, &w.pwav, 31);
        let previa_pequena = media_dif(&referencia.pwv2, &w.pwv2, 15);
        println!(
            "{taxa} Hz vs 44100: PWV3 altura {altura:.2}, PWAV {previa:.2}, PWV2 {previa_pequena:.2}"
        );
        assert!(
            altura < 1.5,
            "{taxa} Hz: PWV3 difere {altura:.2} níveis em média"
        );
        assert!(
            previa < 1.5,
            "{taxa} Hz: PWAV difere {previa:.2} níveis em média"
        );
        assert!(
            previa_pequena < 1.0,
            "{taxa} Hz: PWV2 difere {previa_pequena:.2}"
        );
    }
}

/// Toda taxa suportada rende o mesmo número de entradas por segundo, divisível por 150 ou não.
#[test]
fn numero_de_entradas_segue_a_duracao_em_qualquer_taxa() {
    for taxa in [
        8_000, 11_025, 16_000, 22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000,
    ] {
        for segundos in [1.0_f64, 1.37] {
            let quadros = (f64::from(taxa) * segundos) as usize;
            let pcm: Vec<f32> = (0..quadros)
                .map(|i| 0.5 * (i as f32 * 0.05).sin())
                .collect();
            let mut builder = WaveformBuilder::new(taxa).unwrap();
            builder.push(&pcm);
            let w = builder.finish().unwrap();
            conferir_tamanhos(&w, quadros, taxa, &format!("seno {taxa} Hz, {segundos} s"));
        }
    }
}
