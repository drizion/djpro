//! Compara as ondas geradas pelo DJPro com as que o Rekordbox gravou para o mesmo áudio.
//!
//! `cargo run --release -p djpro-pendrive --example comparar_ondas -- <pasta com manifesto.tsv> <pasta que contém PIONEER/>`
//!
//! O manifesto tem uma linha por faixa: `nome do arquivo<TAB>/PIONEER/USBANLZ/.../ANLZ0000.DAT`.
#![allow(
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "ferramenta de diagnóstico: índices pequenos e saída para o terminal"
)]

use std::path::{Path, PathBuf};

use djpro_pendrive::{anlz::AnlzFile, waveform::WaveformBuilder};

fn ler(path: &Path) -> AnlzFile {
    AnlzFile::parse(&std::fs::read(path).unwrap()).unwrap()
}

/// Fração de bytes iguais e a diferença média absoluta, para um deslocamento de `shift` entradas.
fn comparar(
    real: &[u8],
    novo: &[u8],
    passo: usize,
    shift: isize,
    campo: impl Fn(&[u8]) -> Vec<i32>,
) -> (f64, f64, f64) {
    let (mut igual, mut perto, mut total, mut soma) = (0usize, 0usize, 0usize, 0f64);
    let n = real.len() / passo;
    for i in 0..n {
        let j = i as isize + shift;
        if j < 0 || j as usize >= novo.len() / passo {
            continue;
        }
        let j = j as usize;
        let a = campo(&real[i * passo..(i + 1) * passo]);
        let b = campo(&novo[j * passo..(j + 1) * passo]);
        for (x, y) in a.iter().zip(&b) {
            total += 1;
            let d = (x - y).abs();
            igual += usize::from(d == 0);
            perto += usize::from(d <= 1);
            soma += f64::from(d);
        }
    }
    let t = total.max(1) as f64;
    (igual as f64 / t, perto as f64 / t, soma / t)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let pasta = PathBuf::from(args.next().expect("pasta do manifesto"));
    let raiz = PathBuf::from(args.next().expect("pasta que contém PIONEER"));
    let manifesto = std::fs::read_to_string(pasta.join("manifesto.tsv")).unwrap();

    for linha in manifesto.lines() {
        let (nome, anlz) = linha.split_once('\t').unwrap();
        let audio = pasta.join(nome);
        let dat = raiz.join(anlz.trim_start_matches('/'));
        let (ext, ex2) = (
            ler(&dat.with_extension("EXT")),
            ler(&dat.with_extension("2EX")),
        );
        let dat = ler(&dat);

        let mut b: Option<WaveformBuilder> = None;
        djpro_audio::decode_interleaved(&audio, |bloco, canais, rate| {
            b.get_or_insert_with(|| WaveformBuilder::new(rate).unwrap())
                .push_interleaved(bloco, canais);
        })
        .unwrap();
        let w = b.unwrap().finish().unwrap();

        let n_real = ext.section(b"PWV3").unwrap().payload.len();
        println!(
            "\n{}\n  entradas de detalhe: real {n_real}, DJPro {}",
            &nome[..nome.len().min(70)],
            w.detail_len()
        );

        let altura3 = |c: &[u8]| vec![i32::from(c[0] & 31)];
        let cor3 = |c: &[u8]| vec![i32::from(c[0] >> 5)];
        let altura5 = |c: &[u8]| vec![i32::from((u16::from_be_bytes([c[0], c[1]]) >> 2) & 31)];
        let rgb5 = |c: &[u8]| {
            let v = u16::from_be_bytes([c[0], c[1]]);
            vec![
                i32::from(v >> 13),
                i32::from((v >> 10) & 7),
                i32::from((v >> 7) & 7),
            ]
        };
        let bytes3 = |c: &[u8]| c.iter().map(|x| i32::from(*x)).collect::<Vec<_>>();
        let real3 = &ext.section(b"PWV3").unwrap().payload;
        let real5 = &ext.section(b"PWV5").unwrap().payload;
        let real4 = &ext.section(b"PWV4").unwrap().payload;
        let real7 = &ex2.section(b"PWV7").unwrap().payload;
        let real6 = &ex2.section(b"PWV6").unwrap().payload;
        let realc = &ex2.section(b"PWVC").unwrap().payload;
        let wav = &dat.section(b"PWAV").unwrap().payload;
        let wv2 = &dat.section(b"PWV2").unwrap().payload;

        // Procura o deslocamento (em entradas de 1/150 s) que melhor alinha a altura do PWV3.
        let melhor = (-40..=40_isize)
            .map(|s| (s, comparar(real3, &w.pwv3, 1, s, altura3).2))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        println!(
            "  melhor deslocamento do PWV3: {} entradas (erro médio {:.2})",
            melhor.0, melhor.1
        );
        let s = melhor.0;
        let linha = |nome: &str, r: (f64, f64, f64)| {
            println!(
                "  {nome:<12} iguais {:5.1}%  ±1 {:5.1}%  erro médio {:.2}",
                r.0 * 100.0,
                r.1 * 100.0,
                r.2
            );
        };
        linha("PWV3 altura", comparar(real3, &w.pwv3, 1, s, altura3));
        linha("PWV3 cor", comparar(real3, &w.pwv3, 1, s, cor3));
        linha("PWV5 altura", comparar(real5, &w.pwv5, 2, s, altura5));
        linha("PWV5 rgb", comparar(real5, &w.pwv5, 2, s, rgb5));
        linha("PWV7", comparar(real7, &w.pwv7, 3, s, bytes3));
        linha("PWV6", comparar(real6, &w.pwv6, 3, 0, bytes3));
        linha(
            "PWV4",
            comparar(real4, &w.pwv4, 6, 0, |c| {
                c.iter().map(|x| i32::from(*x as i8)).collect()
            }),
        );
        linha(
            "PWAV altura",
            comparar(wav, &w.pwav, 1, 0, |c| vec![i32::from(c[0] & 31)]),
        );
        linha(
            "PWAV cor",
            comparar(wav, &w.pwav, 1, 0, |c| vec![i32::from(c[0] >> 5)]),
        );
        linha(
            "PWV2",
            comparar(wv2, &w.pwv2, 1, 0, |c| vec![i32::from(c[0] & 15)]),
        );
        println!(
            "  PWVC real {:?} DJPro {:?}",
            realc
                .chunks(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
            w.pwvc
        );
    }
}
