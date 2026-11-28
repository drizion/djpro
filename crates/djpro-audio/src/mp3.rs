//! Conversão para MP3 (spec §8): preset "Compatível XDJ" — MP3 320 kbps CBR, 44,1 kHz, estéreo.
//!
//! Pipeline: decodifica (symphonia) → estéreo (mono duplica, 3+ canais usa os dois primeiros)
//! → LAME (reamostra para 44,1 kHz por dentro) → grava num arquivo temporário → verifica
//! decodificando o resultado e comparando a duração → renomeia. Nunca sobrescreve um arquivo
//! existente e nunca deixa um MP3 pela metade no destino.

use std::{
    fs,
    io::Write,
    num::NonZeroU32,
    path::{Path, PathBuf},
};

use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Quality, max_required_buffer_size};

use crate::{Error, Result, decode_interleaved, decode_mono};

/// Taxa de saída do preset.
pub const OUTPUT_RATE: u32 = 44_100;
/// Bitrate do preset, em kbps.
pub const BITRATE_KBPS: u32 = 320;
/// Diferença máxima de duração aceita na verificação (atraso do codificador e padding).
const MAX_DURATION_DRIFT_MS: u64 = 150;

/// O que a conversão produziu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    pub path: PathBuf,
    pub duration_ms: u64,
    pub bytes: u64,
}

/// Caminho do MP3 ao lado do original: mesma pasta e mesmo nome, extensão `.mp3`.
#[must_use]
pub fn sibling_path(src: &Path) -> PathBuf {
    src.with_extension("mp3")
}

fn to_i16(x: f32) -> i16 {
    #[allow(clippy::cast_possible_truncation)]
    {
        (x.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
    }
}

fn mp3_error(what: &str, e: impl std::fmt::Debug) -> Error {
    Error::Decode(format!("{what}: {e:?}"))
}

/// Converte `src` para MP3 320 em `dst`.
///
/// # Errors
/// - [`Error::Io`] se `dst` já existe (nunca sobrescreve) ou não dá para gravar;
/// - [`Error::Unsupported`]/[`Error::Decode`] se a origem não decodifica ou o resultado não
///   passa na verificação de duração.
pub fn encode_mp3_320(src: &Path, dst: &Path) -> Result<Converted> {
    if dst.exists() {
        return Err(Error::Io(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "o destino já existe",
        )));
    }
    let tmp = dst.with_extension("mp3.djpro-tmp");
    let outcome = encode_to(src, &tmp).and_then(|source_ms| {
        verify(&tmp, source_ms)?;
        fs::rename(&tmp, dst)?;
        Ok(source_ms)
    });
    match outcome {
        Ok(_) => {
            let meta = fs::metadata(dst)?;
            let duration_ms = duration_ms(dst)?;
            Ok(Converted {
                path: dst.to_path_buf(),
                duration_ms,
                bytes: meta.len(),
            })
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Codifica para `out` e devolve a duração da origem em ms.
fn encode_to(src: &Path, out: &Path) -> Result<u64> {
    let mut file = fs::File::create(out)?;
    let mut encoder: Option<mp3lame_encoder::Encoder> = None;
    let mut buf: Vec<u8> = Vec::new();
    let mut frames: u64 = 0;
    let mut source_rate = OUTPUT_RATE;
    let (mut left, mut right) = (Vec::<i16>::new(), Vec::<i16>::new());
    let mut failure: Option<Error> = None;

    decode_interleaved(src, |samples, channels, rate| {
        if failure.is_some() {
            return;
        }
        let step = (|| -> Result<()> {
            if encoder.is_none() {
                source_rate = rate;
                let mut b = Builder::new().ok_or_else(|| mp3_error("LAME", "indisponível"))?;
                b.set_num_channels(2).map_err(|e| mp3_error("canais", e))?;
                b.set_sample_rate(rate).map_err(|e| mp3_error("taxa", e))?;
                b.set_output_sample_rate(NonZeroU32::new(OUTPUT_RATE))
                    .map_err(|e| mp3_error("taxa de saída", e))?;
                b.set_brate(Bitrate::Kbps320)
                    .map_err(|e| mp3_error("bitrate", e))?;
                b.set_quality(Quality::Good)
                    .map_err(|e| mp3_error("qualidade", e))?;
                encoder = Some(b.build().map_err(|e| mp3_error("LAME", e))?);
            }
            left.clear();
            right.clear();
            for frame in samples.chunks_exact(channels) {
                left.push(to_i16(frame[0]));
                right.push(to_i16(*frame.get(1).unwrap_or(&frame[0])));
            }
            frames += left.len() as u64;
            buf.clear();
            // O LAME escreve direto na capacidade livre: ela precisa existir antes.
            buf.reserve(max_required_buffer_size(left.len()));
            if let Some(enc) = encoder.as_mut() {
                enc.encode_to_vec(
                    DualPcm {
                        left: &left,
                        right: &right,
                    },
                    &mut buf,
                )
                .map_err(|e| mp3_error("codificar", e))?;
            }
            file.write_all(&buf)?;
            Ok(())
        })();
        if let Err(e) = step {
            failure = Some(e);
        }
    })?;
    if let Some(e) = failure {
        return Err(e);
    }
    let mut enc = encoder.ok_or_else(|| Error::Decode("faixa sem áudio".into()))?;
    buf.clear();
    buf.reserve(max_required_buffer_size(0));
    enc.flush_to_vec::<FlushNoGap>(&mut buf)
        .map_err(|e| mp3_error("finalizar", e))?;
    file.write_all(&buf)?;
    file.sync_all()?;
    Ok(frames * 1000 / u64::from(source_rate.max(1)))
}

/// Duração (ms) decodificando o arquivo.
fn duration_ms(path: &Path) -> Result<u64> {
    let mut samples: u64 = 0;
    let rate = decode_mono(path, |block, _| samples += block.len() as u64)?;
    Ok(samples * 1000 / u64::from(rate.max(1)))
}

/// O MP3 precisa decodificar e ter (quase) a duração da origem.
fn verify(mp3: &Path, source_ms: u64) -> Result<()> {
    let got = duration_ms(mp3)?;
    if got.abs_diff(source_ms) > MAX_DURATION_DRIFT_MS {
        return Err(Error::Decode(format!(
            "duração difere: origem {source_ms} ms, MP3 {got} ms"
        )));
    }
    Ok(())
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
mod tests {
    use super::*;

    fn wav(path: &Path, rate: u32, channels: u16, seconds: u32) {
        let frames = rate * seconds;
        let mut data = Vec::new();
        for i in 0..frames {
            let t = i as f32 / rate as f32;
            for c in 0..channels {
                let hz = 440.0 * (1.0 + f32::from(c) * 0.5);
                let v = ((std::f32::consts::TAU * hz * t).sin() * 0.5 * 32767.0) as i16;
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
        w.extend_from_slice(&(2 * channels).to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        fs::write(path, w).unwrap();
    }

    #[test]
    fn converts_stereo_and_mono_and_resamples_to_44100() {
        let dir = tempfile::tempdir().unwrap();
        for (name, rate, ch) in [
            ("a.wav", 44_100, 2),
            ("b.wav", 48_000, 2),
            ("c.wav", 22_050, 1),
        ] {
            let src = dir.path().join(name);
            wav(&src, rate, ch, 4);
            let out = sibling_path(&src);
            let done = encode_mp3_320(&src, &out).unwrap();
            assert_eq!(done.path, out);
            assert!(
                (3_900..=4_100).contains(&done.duration_ms),
                "{name}: {}",
                done.duration_ms
            );
            // 320 kbps ≈ 40 KB/s: 4 s ≈ 160 KB.
            assert!(
                (140_000..=180_000).contains(&done.bytes),
                "{name}: {}",
                done.bytes
            );
            // O resultado decodifica a 44,1 kHz.
            let rate_out = decode_mono(&out, |_, _| {}).unwrap();
            assert_eq!(rate_out, 44_100);
        }
    }

    #[test]
    fn never_overwrites_and_leaves_no_temp_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.wav");
        wav(&src, 44_100, 2, 3);
        let out = sibling_path(&src);
        fs::write(&out, b"meu mp3").unwrap();
        assert!(encode_mp3_320(&src, &out).is_err());
        assert_eq!(fs::read(&out).unwrap(), b"meu mp3");

        let bad = dir.path().join("x.wav");
        fs::write(&bad, b"lixo").unwrap();
        let bad_out = sibling_path(&bad);
        assert!(encode_mp3_320(&bad, &bad_out).is_err());
        assert!(!bad_out.exists());
        assert!(!bad_out.with_extension("mp3.djpro-tmp").exists());
    }
}
