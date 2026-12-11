//! Síntese das faixas de teste: clique de metrônomo em BPM conhecido, gravado como WAV/AIFF
//! (direto, sem programa externo) ou convertido pelo `ffmpeg` (MP3, FLAC, AAC, ALAC).

use std::f32::consts::TAU;
use std::path::Path;
use std::process::Command;

/// Uma parte do andamento: `bpm` até `until_ms`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Segment {
    pub(crate) bpm: f64,
    pub(crate) until_ms: f64,
}

/// Instantes (ms) das batidas: a primeira em `first_ms`, seguindo o andamento de cada trecho.
pub(crate) fn beat_times(first_ms: f64, segments: &[Segment]) -> Vec<f64> {
    let mut times = Vec::new();
    let mut t = first_ms;
    for seg in segments {
        let period = 60_000.0 / seg.bpm;
        while t < seg.until_ms {
            times.push(t);
            t += period;
        }
    }
    times
}

/// Mono, `rate` Hz, `duration_ms`: um estalo de 1 kHz (2 kHz no tempo 1 de cada compasso) em cada
/// batida, com queda exponencial de ~12 ms. Silêncio entre eles.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "posições em amostras de áudio: valores pequenos"
)]
pub(crate) fn click_track(rate: u32, duration_ms: f64, beats: &[f64]) -> Vec<f32> {
    let total = (duration_ms * f64::from(rate) / 1000.0) as usize;
    let mut out = vec![0.0_f32; total];
    let burst = (f64::from(rate) * 0.08) as usize;
    for (n, &ms) in beats.iter().enumerate() {
        let start = (ms * f64::from(rate) / 1000.0).round() as usize;
        let freq = if n % 4 == 0 { 2000.0 } else { 1000.0 };
        for i in 0..burst {
            let Some(slot) = out.get_mut(start + i) else {
                break;
            };
            let t = i as f32 / rate as f32;
            *slot += 0.8 * (-t / 0.012).exp() * (TAU * freq * t).sin();
        }
    }
    out
}

/// Formato de PCM de um WAV ou AIFF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pcm {
    Int16,
    Int24,
    Float32,
}

impl Pcm {
    fn bytes(self) -> usize {
        match self {
            Pcm::Int16 => 2,
            Pcm::Int24 => 3,
            Pcm::Float32 => 4,
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "amostra normalizada para o inteiro de 16 ou 24 bits"
)]
fn encode(samples: &[f32], pcm: Pcm, big_endian: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * pcm.bytes());
    for &s in samples {
        let s = s.clamp(-1.0, 1.0);
        let mut b: Vec<u8> = match pcm {
            Pcm::Int16 => ((s * 32767.0).round() as i16).to_le_bytes().to_vec(),
            Pcm::Int24 => ((s * 8_388_607.0).round() as i32).to_le_bytes()[..3].to_vec(),
            Pcm::Float32 => s.to_le_bytes().to_vec(),
        };
        if big_endian {
            b.reverse();
        }
        out.extend_from_slice(&b);
    }
    out
}

fn chunk(out: &mut Vec<u8>, id: [u8; 4], body: &[u8], big_endian: bool) {
    out.extend_from_slice(&id);
    let len = u32::try_from(body.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&if big_endian {
        len.to_be_bytes()
    } else {
        len.to_le_bytes()
    });
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

/// WAV estéreo (o mesmo clique nos dois canais). `extensible` usa `WAVE_FORMAT_EXTENSIBLE`
/// (cabeçalho de 40 bytes), como muitos programas gravam 24 bits.
pub(crate) fn wav(mono: &[f32], rate: u32, pcm: Pcm, extensible: bool) -> Vec<u8> {
    let stereo: Vec<f32> = mono.iter().flat_map(|&s| [s, s]).collect();
    let bits = u16::try_from(pcm.bytes() * 8).unwrap_or(16);
    let align = 2 * bits / 8;
    let float = pcm == Pcm::Float32;
    let mut fmt = Vec::new();
    let tag: u16 = if extensible {
        0xFFFE
    } else if float {
        3
    } else {
        1
    };
    fmt.extend_from_slice(&tag.to_le_bytes());
    fmt.extend_from_slice(&2_u16.to_le_bytes());
    fmt.extend_from_slice(&rate.to_le_bytes());
    fmt.extend_from_slice(&(rate * u32::from(align)).to_le_bytes());
    fmt.extend_from_slice(&align.to_le_bytes());
    fmt.extend_from_slice(&bits.to_le_bytes());
    if extensible {
        fmt.extend_from_slice(&22_u16.to_le_bytes());
        fmt.extend_from_slice(&bits.to_le_bytes());
        fmt.extend_from_slice(&3_u32.to_le_bytes()); // frente esquerda + direita
        let sub: u16 = if float { 3 } else { 1 };
        fmt.extend_from_slice(&sub.to_le_bytes());
        fmt.extend_from_slice(&[
            0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
        ]);
    }
    let mut body = b"WAVE".to_vec();
    chunk(&mut body, *b"fmt ", &fmt, false);
    chunk(&mut body, *b"data", &encode(&stereo, pcm, false), false);
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&u32::try_from(body.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// A taxa de amostragem como número de 80 bits (IEEE extendido), como o AIFF exige.
fn extended80(rate: u32) -> [u8; 10] {
    let exp = rate.ilog2(); // posição do bit mais alto
    let biased = u16::try_from(16383 + exp).unwrap_or(16383);
    let mantissa = u64::from(rate) << (63 - exp);
    let mut out = [0_u8; 10];
    out[..2].copy_from_slice(&biased.to_be_bytes());
    out[2..].copy_from_slice(&mantissa.to_be_bytes());
    out
}

/// AIFF estéreo de 16 ou 24 bits.
pub(crate) fn aiff(mono: &[f32], rate: u32, pcm: Pcm) -> Vec<u8> {
    assert!(pcm != Pcm::Float32, "AIFF aqui é só inteiro");
    let stereo: Vec<f32> = mono.iter().flat_map(|&s| [s, s]).collect();
    let bits = u16::try_from(pcm.bytes() * 8).unwrap_or(16);
    let mut comm = Vec::new();
    comm.extend_from_slice(&2_u16.to_be_bytes());
    comm.extend_from_slice(&u32::try_from(mono.len()).unwrap_or(0).to_be_bytes());
    comm.extend_from_slice(&bits.to_be_bytes());
    comm.extend_from_slice(&extended80(rate));
    let mut ssnd = vec![0_u8; 8]; // deslocamento e tamanho de bloco
    ssnd.extend_from_slice(&encode(&stereo, pcm, true));
    let mut body = b"AIFF".to_vec();
    chunk(&mut body, *b"COMM", &comm, true);
    chunk(&mut body, *b"SSND", &ssnd, true);
    let mut out = b"FORM".to_vec();
    out.extend_from_slice(&u32::try_from(body.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(&body);
    out
}

/// Converte um WAV com o `ffmpeg` (`args` entre a entrada e a saída). Erro com o texto dele.
pub(crate) fn ffmpeg_convert(
    ffmpeg: &str,
    input: &Path,
    output: &Path,
    args: &[&str],
) -> Result<(), String> {
    let out = Command::new(ffmpeg)
        .args(["-y", "-v", "error", "-i"])
        .arg(input)
        .args(["-map_metadata", "-1"])
        .args(args)
        .arg(output)
        .output()
        .map_err(|e| format!("não consegui rodar `{ffmpeg}`: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// Primeira linha de `ffmpeg -version`, ou `None` se o programa não existe.
pub(crate) fn ffmpeg_version(ffmpeg: &str) -> Option<String> {
    let out = Command::new(ffmpeg).arg("-version").output().ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or("ffmpeg")
            .to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beats_follow_each_tempo_segment() {
        let beats = beat_times(
            500.0,
            &[
                Segment {
                    bpm: 120.0,
                    until_ms: 2500.0,
                },
                Segment {
                    bpm: 60.0,
                    until_ms: 6000.0,
                },
            ],
        );
        assert_eq!(
            beats,
            [
                500.0, 1000.0, 1500.0, 2000.0, 2500.0, 3500.0, 4500.0, 5500.0
            ]
        );
    }

    #[test]
    fn click_sits_on_the_beat_and_silence_elsewhere() {
        let samples = click_track(8000, 2000.0, &[500.0]);
        assert_eq!(samples.len(), 16_000);
        assert!(samples[..4000].iter().all(|s| *s == 0.0));
        assert!(samples[4000..4100].iter().any(|s| s.abs() > 0.1));
    }

    #[test]
    fn wav_headers_are_consistent() {
        let mono = vec![0.0_f32; 100];
        for (pcm, ext, fmt_len) in [
            (Pcm::Int16, false, 16),
            (Pcm::Int24, false, 16),
            (Pcm::Int24, true, 40),
            (Pcm::Float32, false, 16),
        ] {
            let w = wav(&mono, 48000, pcm, ext);
            assert_eq!(&w[..4], b"RIFF");
            let riff = u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize;
            assert_eq!(riff + 8, w.len());
            assert_eq!(u32::from_le_bytes(w[16..20].try_into().unwrap()), fmt_len);
            let data = 20 + fmt_len as usize;
            assert_eq!(&w[data..data + 4], b"data");
            let len = u32::from_le_bytes(w[data + 4..data + 8].try_into().unwrap()) as usize;
            assert_eq!(len, 100 * 2 * pcm.bytes());
        }
    }

    #[test]
    fn aiff_rate_is_80_bit_extended() {
        assert_eq!(
            extended80(44100),
            [0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            extended80(48000),
            [0x40, 0x0E, 0xBB, 0x80, 0, 0, 0, 0, 0, 0]
        );
        let a = aiff(&[0.0; 10], 44100, Pcm::Int16);
        assert_eq!(&a[..4], b"FORM");
        assert_eq!(
            u32::from_be_bytes(a[4..8].try_into().unwrap()) as usize + 8,
            a.len()
        );
    }
}
