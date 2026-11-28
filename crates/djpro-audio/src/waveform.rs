//! Waveform em três bandas (graves, médios, agudos) para o painel da spec §10.7.
//!
//! Cada "bin" cobre `1/BINS_PER_SEC` segundo e guarda o pico de cada banda em 8 bits. A UI
//! monta os níveis menores (mipmaps) por agrupamento de máximos, então o zoom é instantâneo.

// DSP: conversões numéricas entre amostras, taxas e bytes são intencionais e limitadas.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::path::Path;

use crate::{Error, Result, decode_mono};

/// Resolução base: 5 ms por bin (uma faixa de 6 min ≈ 216 KB).
pub const BINS_PER_SEC: u32 = 200;
/// Corte entre graves e médios.
const LOW_HZ: f32 = 250.0;
/// Corte entre médios e agudos.
const HIGH_HZ: f32 = 4000.0;
const MAGIC: &[u8; 4] = b"DJW1";
const HEADER: usize = 16;

/// Picos por banda, `[grave, médio, agudo]`, normalizados para 0–255.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waveform {
    pub bins_per_sec: u32,
    pub duration_ms: u32,
    pub bins: Vec<[u8; 3]>,
}

/// Filtro de um polo (passa-baixas).
struct OnePole {
    a: f32,
    y: f32,
}

impl OnePole {
    fn new(cutoff: f32, rate: f32) -> Self {
        Self {
            a: 1.0 - (-std::f32::consts::TAU * cutoff / rate).exp(),
            y: 0.0,
        }
    }

    fn step(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }
}

/// Gera a waveform de um arquivo de áudio.
///
/// # Errors
/// Formato não suportado ou arquivo ilegível.
pub fn generate(path: &Path) -> Result<Waveform> {
    let mut raw: Vec<[f32; 3]> = Vec::new();
    let mut filters: Option<(OnePole, OnePole, f32)> = None;
    let mut acc = [0f32; 3];
    let mut left = 0f32; // amostras restantes no bin atual
    let mut total: u64 = 0;

    let rate = decode_mono(path, |block, rate| {
        let (lo, hi, per_bin) = filters.get_or_insert_with(|| {
            let r = rate as f32;
            (
                OnePole::new(LOW_HZ, r),
                OnePole::new(HIGH_HZ, r),
                r / BINS_PER_SEC as f32,
            )
        });
        for &x in block {
            let below_low = lo.step(x);
            let below_high = hi.step(x);
            let bands = [below_low, below_high - below_low, x - below_high];
            for (a, b) in acc.iter_mut().zip(bands) {
                *a = a.max(b.abs());
            }
            total += 1;
            left -= 1.0;
            if left <= 0.0 {
                raw.push(std::mem::take(&mut acc));
                left += *per_bin;
            }
        }
    })?;
    if total > 0 && acc.iter().any(|&v| v > 0.0) {
        raw.push(acc);
    }
    if raw.is_empty() {
        return Err(Error::Decode("faixa sem áudio".into()));
    }

    // Ganho comum: preserva a proporção entre as bandas (que vira a cor). A curva
    // raiz-quadrada realça trechos calmos, como nos players de DJ.
    let peak = raw.iter().flatten().fold(0f32, |m, &v| m.max(v)).max(1e-6);
    let bins = raw
        .iter()
        .map(|b| b.map(|v| ((v / peak).sqrt() * 255.0).round().clamp(0.0, 255.0) as u8))
        .collect();
    Ok(Waveform {
        bins_per_sec: BINS_PER_SEC,
        duration_ms: (total * 1000 / u64::from(rate))
            .try_into()
            .unwrap_or(u32::MAX),
        bins,
    })
}

impl Waveform {
    /// Formato binário (também usado no cache e no IPC): `DJW1`, bins/s, duração (ms),
    /// quantidade de bins (u32 little-endian) e 3 bytes por bin.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER + self.bins.len() * 3);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.bins_per_sec.to_le_bytes());
        out.extend_from_slice(&self.duration_ms.to_le_bytes());
        out.extend_from_slice(
            &u32::try_from(self.bins.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        out.extend(self.bins.iter().flatten());
        out
    }

    /// Lê o formato de [`Waveform::to_bytes`].
    ///
    /// # Errors
    /// [`Error::BadCache`] se o conteúdo estiver truncado ou não for uma waveform.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        let word = |i: usize| -> Option<u32> {
            Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
        };
        if b.get(..4) != Some(MAGIC) {
            return Err(Error::BadCache);
        }
        let (bins_per_sec, duration_ms, count) = (
            word(4).ok_or(Error::BadCache)?,
            word(8).ok_or(Error::BadCache)?,
            word(12).ok_or(Error::BadCache)? as usize,
        );
        let data = b.get(HEADER..HEADER + count * 3).ok_or(Error::BadCache)?;
        Ok(Self {
            bins_per_sec,
            duration_ms,
            bins: data.as_chunks::<3>().0.to_vec(),
        })
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
mod tests {
    use super::*;

    /// WAV PCM 16 bits mono com uma senoide.
    fn sine_wav(dir: &Path, name: &str, hz: f32, seconds: f32) -> std::path::PathBuf {
        let rate = 44_100u32;
        let n = (rate as f32 * seconds) as u32;
        let mut data = Vec::new();
        for i in 0..n {
            let s = (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * 0.8;
            data.extend_from_slice(&((s * f32::from(i16::MAX)) as i16).to_le_bytes());
        }
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&1u16.to_le_bytes()); // canais
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        let p = dir.join(name);
        std::fs::write(&p, w).unwrap();
        p
    }

    fn mean(w: &Waveform, band: usize) -> f32 {
        // Ignora o início, onde o filtro ainda está assentando.
        let skip = w.bins.len() / 4;
        let v = &w.bins[skip..];
        v.iter().map(|b| f32::from(b[band])).sum::<f32>() / v.len() as f32
    }

    #[test]
    fn bands_follow_frequency() {
        let dir = tempfile::tempdir().unwrap();
        let bass = generate(&sine_wav(dir.path(), "grave.wav", 80.0, 2.0)).unwrap();
        let mid = generate(&sine_wav(dir.path(), "medio.wav", 1000.0, 2.0)).unwrap();
        let treble = generate(&sine_wav(dir.path(), "agudo.wav", 10_000.0, 2.0)).unwrap();

        assert!(mean(&bass, 0) > mean(&bass, 1) && mean(&bass, 0) > mean(&bass, 2));
        assert!(mean(&mid, 1) > mean(&mid, 0) && mean(&mid, 1) > mean(&mid, 2));
        assert!(mean(&treble, 2) > mean(&treble, 0) && mean(&treble, 2) > mean(&treble, 1));
    }

    #[test]
    fn length_matches_duration() {
        let dir = tempfile::tempdir().unwrap();
        let w = generate(&sine_wav(dir.path(), "a.wav", 440.0, 2.0)).unwrap();
        assert!((1999..=2001).contains(&w.duration_ms), "{}", w.duration_ms);
        assert!(w.bins.len().abs_diff(400) <= 2, "{}", w.bins.len());
    }

    #[test]
    fn bytes_round_trip_and_reject_garbage() {
        let dir = tempfile::tempdir().unwrap();
        let w = generate(&sine_wav(dir.path(), "a.wav", 440.0, 1.0)).unwrap();
        assert_eq!(Waveform::from_bytes(&w.to_bytes()).unwrap(), w);
        assert!(Waveform::from_bytes(b"lixo").is_err());
        assert!(Waveform::from_bytes(&w.to_bytes()[..30]).is_err());
    }

    #[test]
    fn unsupported_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.mp3");
        std::fs::write(&p, b"nao e audio").unwrap();
        assert!(generate(&p).is_err());
    }
}
