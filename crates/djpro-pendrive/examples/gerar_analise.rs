//! Gera os três arquivos de análise (`.DAT`, `.EXT`, `.2EX`) de um áudio, para olhar de perto.
//!
//! `cargo run -p djpro-pendrive --example gerar_analise -- <áudio> <pasta de saída>`
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use djpro_pendrive::{
    analysis::{AnalysisFiles, TrackAnalysis},
    anlz::{Beat, BeatGrid},
    waveform::WaveformBuilder,
};

fn main() {
    let mut args = std::env::args().skip(1);
    let audio = args.next().expect("áudio");
    let saida = args.next().expect("pasta de saída");

    let mut builder: Option<WaveformBuilder> = None;
    let rate = djpro_audio::decode_interleaved(Path::new(&audio), |block, canais, rate| {
        builder
            .get_or_insert_with(|| WaveformBuilder::new(rate).unwrap())
            .push_interleaved(block, canais);
    })
    .expect("decodificar");
    let ondas = builder.expect("áudio vazio").finish().unwrap();

    // Grade fixa de 128 BPM só para este exemplo.
    let grade = BeatGrid {
        offset_ms: 0,
        beats: (0..64)
            .map(|i| Beat {
                number: (i % 4) as u16 + 1,
                tempo_x100: 12800,
                time_ms: 100 + i * 469,
            })
            .collect(),
    };
    let arquivos = AnalysisFiles::build(&TrackAnalysis {
        audio_path: "/Contents/exemplo/faixa.mp3",
        grid: &grade,
        cues: &[],
        waveforms: &ondas,
        mp3_samples: djpro_pendrive::mp3::scan(&std::fs::read(&audio).unwrap())
            .map(|i| i.total_samples()),
    });
    std::fs::create_dir_all(&saida).unwrap();
    for (nome, f) in [
        ("ANLZ0000.DAT", &arquivos.dat),
        ("ANLZ0000.EXT", &arquivos.ext),
        ("ANLZ0000.2EX", &arquivos.ex2),
    ] {
        let bytes = f.build();
        std::fs::write(Path::new(&saida).join(nome), &bytes).unwrap();
        println!("{nome}: {} bytes", bytes.len());
    }
    println!("taxa {rate} Hz, {} entradas de detalhe", ondas.detail_len());
}
