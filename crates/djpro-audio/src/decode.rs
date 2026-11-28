//! Decodificação para PCM mono em `f32`.

// Conversão da contagem de canais (≤ 32) para `f32` é exata.
#![allow(clippy::cast_precision_loss)]

use std::{fs::File, path::Path};

use symphonia::core::{
    audio::SampleBuffer, codecs::DecoderOptions, errors::Error as SymError, formats::FormatOptions,
    io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
};

use crate::{Error, Result};

/// Decodifica o arquivo inteiro e entrega blocos mono (média dos canais) ao `sink`, junto com
/// a taxa de amostragem. Devolve a taxa de amostragem.
///
/// Pacotes corrompidos no meio do arquivo são ignorados: uma faixa com um trecho ruim ainda
/// gera waveform.
///
/// # Errors
/// Formato desconhecido, arquivo ilegível ou sem faixa de áudio.
pub fn decode_mono(path: &Path, mut sink: impl FnMut(&[f32], u32)) -> Result<u32> {
    let mut mono: Vec<f32> = Vec::new();
    decode_interleaved(path, |samples, channels, rate| {
        mono.clear();
        mono.extend(
            samples
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
        sink(&mono, rate);
    })
}

/// Decodifica o arquivo inteiro entregando blocos **intercalados** (L R L R…) com a contagem de
/// canais e a taxa de amostragem. Devolve a taxa de amostragem.
///
/// # Errors
/// Formato desconhecido, arquivo ilegível ou sem faixa de áudio.
pub fn decode_interleaved(path: &Path, mut sink: impl FnMut(&[f32], usize, u32)) -> Result<u32> {
    let file = File::open(path)?;
    let stream = MediaSourceStream::new(
        Box::new(file),
        symphonia::core::io::MediaSourceStreamOptions::default(),
    );
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| Error::Unsupported(e.to_string()))?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| Error::Unsupported("sem faixa de áudio".into()))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| Error::Unsupported(e.to_string()))?;

    let mut rate = track.codec_params.sample_rate.unwrap_or(0);
    let mut samples: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(Error::Decode(e.to_string())),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let block = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(e)) => {
                tracing::debug!(erro = e, "pacote ignorado");
                continue;
            }
            Err(e) => return Err(Error::Decode(e.to_string())),
        };
        let spec = *block.spec();
        rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let buf = samples.get_or_insert_with(|| SampleBuffer::new(block.capacity() as u64, spec));
        buf.copy_interleaved_ref(block);

        sink(buf.samples(), channels, rate);
    }
    if rate == 0 {
        return Err(Error::Decode("taxa de amostragem desconhecida".into()));
    }
    Ok(rate)
}
