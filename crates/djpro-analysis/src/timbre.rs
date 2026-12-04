//! Características de timbre para a similaridade básica (spec §7.6, MVP antes do embedding):
//! estatísticas de MFCC e do espectro, calculadas sobre o PCM mono no mesmo passe da assinatura.
//!
//! A faixa é amostrada em quadros de ~46 ms a cada ~0,1 s (não precisa de todos para uma média
//! estável). Quadros em silêncio ficam de fora. O vetor final tem [`DIMS`] números:
//! média e desvio de 13 MFCC (sem o c0, que é só volume), centroide, rolloff, planura,
//! fluxo espectral (densidade de ataques) e a variação de volume.

use std::sync::Arc;

use rustfft::{Fft, FftPlanner, num_complex::Complex32};

use crate::Error;

/// Versão do cálculo. Mudou → os vetores antigos são recalculados.
pub const TIMBRE_VERSION: &str = "timbre-1";
/// Identificador do "modelo" na tabela de embeddings.
pub const TIMBRE_MODEL: &str = "timbre";
/// Tamanho do vetor.
pub const DIMS: usize = 31;

const MFCC: usize = 13;
const MEL_BANDS: usize = 26;
const F_MIN: f32 = 40.0;
const F_MAX: f32 = 8_000.0;
/// Quadros mais baixos que isto (dBFS) são silêncio.
const SILENCE_DB: f32 = -50.0;
/// Mínimo de quadros com som para o vetor valer alguma coisa (~2 s de música).
const MIN_FRAMES: usize = 20;

/// Acumula PCM mono aos poucos e calcula as estatísticas no fim.
pub struct TimbreBuilder {
    size: usize,
    hop: usize,
    rate: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Filtros mel: (primeiro bin, pesos).
    mel: Vec<(usize, Vec<f32>)>,
    pending: Vec<f32>,
    /// Amostras a pular antes do próximo quadro.
    skip: usize,
    prev_mag: Vec<f32>,
    frames: Vec<[f32; MFCC]>,
    centroid: f64,
    rolloff: f64,
    flatness: f64,
    flux: f64,
    volume: Vec<f32>,
}

impl std::fmt::Debug for TimbreBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TimbreBuilder")
            .field("rate", &self.rate)
            .field("frames", &self.frames.len())
            .finish_non_exhaustive()
    }
}

fn hz_to_mel(f: f32) -> f32 {
    2595.0 * (1.0 + f / 700.0).log10()
}

fn mel_to_hz(m: f32) -> f32 {
    700.0 * (10f32.powf(m / 2595.0) - 1.0)
}

/// Banco de filtros triangulares na escala mel, de `F_MIN` até `F_MAX` (ou a metade da taxa).
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn mel_filters(size: usize, rate: f32) -> Vec<(usize, Vec<f32>)> {
    let top = F_MAX.min(rate / 2.0);
    let (lo, hi) = (hz_to_mel(F_MIN), hz_to_mel(top));
    let bin = |hz: f32| hz * size as f32 / rate;
    let points: Vec<f32> = (0..MEL_BANDS + 2)
        .map(|i| {
            bin(mel_to_hz(
                lo + (hi - lo) * i as f32 / (MEL_BANDS + 1) as f32,
            ))
        })
        .collect();
    points
        .windows(3)
        .map(|w| {
            let (a, b, c) = (w[0], w[1], w[2]);
            let first = a.floor().max(0.0) as usize;
            let last = c.ceil() as usize;
            let weights = (first..=last)
                .map(|k| {
                    let k = k as f32;
                    if k <= a || k >= c {
                        0.0
                    } else if k <= b {
                        (k - a) / (b - a).max(1e-6)
                    } else {
                        (c - k) / (c - b).max(1e-6)
                    }
                })
                .collect();
            (first, weights)
        })
        .collect()
}

impl TimbreBuilder {
    /// # Errors
    /// Taxa de amostragem impossível (zero).
    pub fn new(sample_rate: u32) -> Result<Self, Error> {
        if sample_rate == 0 {
            return Err(Error::TooShort(0));
        }
        // ~46 ms por quadro (2048 amostras a 44,1 kHz) e um quadro a cada ~0,1 s.
        let size = if sample_rate > 64_000 { 4096 } else { 2048 };
        let hop = (sample_rate as usize / 10).max(size / 2);
        #[allow(clippy::cast_precision_loss)]
        let window = (0..size)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (size - 1) as f32).cos())
            .collect();
        #[allow(clippy::cast_precision_loss)]
        let rate = sample_rate as f32;
        Ok(Self {
            size,
            hop,
            rate,
            fft: FftPlanner::new().plan_fft_forward(size),
            window,
            mel: mel_filters(size, rate),
            pending: Vec::with_capacity(size * 2),
            skip: 0,
            prev_mag: Vec::new(),
            frames: Vec::new(),
            centroid: 0.0,
            rolloff: 0.0,
            flatness: 0.0,
            flux: 0.0,
            volume: Vec::new(),
        })
    }

    /// Alimenta com amostras mono em `f32` (-1.0..=1.0).
    pub fn push(&mut self, mono: &[f32]) {
        let mut data = mono;
        if self.skip > 0 {
            let n = self.skip.min(data.len());
            self.skip -= n;
            data = &data[n..];
        }
        self.pending.extend_from_slice(data);
        while self.pending.len() >= self.size {
            let frame: Vec<f32> = self.pending[..self.size].to_vec();
            self.frame(&frame);
            if self.hop >= self.pending.len() {
                self.skip = self.hop - self.pending.len();
                self.pending.clear();
            } else {
                self.pending.drain(..self.hop);
            }
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn frame(&mut self, samples: &[f32]) {
        let energy: f32 = samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32;
        let db = 10.0 * energy.max(1e-12).log10();
        if db < SILENCE_DB {
            self.prev_mag.clear();
            return;
        }
        let mut buf: Vec<Complex32> = samples
            .iter()
            .zip(&self.window)
            .map(|(x, w)| Complex32::new(x * w, 0.0))
            .collect();
        self.fft.process(&mut buf);
        let half = self.size / 2;
        let power: Vec<f32> = buf[..=half].iter().map(Complex32::norm_sqr).collect();
        let mag: Vec<f32> = power.iter().map(|p| p.sqrt()).collect();
        let hz_per_bin = self.rate / self.size as f32;
        let nyquist = self.rate / 2.0;

        // MFCC: log da energia em cada banda mel, depois DCT-II (c1..c13).
        let bands: Vec<f32> = self
            .mel
            .iter()
            .map(|(first, w)| {
                let e: f32 = w
                    .iter()
                    .enumerate()
                    .filter_map(|(i, wt)| power.get(first + i).map(|p| p * wt))
                    .sum();
                (e + 1e-10).ln()
            })
            .collect();
        let mut coeffs = [0f32; MFCC];
        for (c, out) in coeffs.iter_mut().enumerate() {
            let n = (c + 1) as f32;
            *out = bands
                .iter()
                .enumerate()
                .map(|(m, e)| {
                    e * (std::f32::consts::PI * n * (m as f32 + 0.5) / MEL_BANDS as f32).cos()
                })
                .sum::<f32>()
                / MEL_BANDS as f32;
        }
        self.frames.push(coeffs);

        // Espectro: centroide e rolloff (em fração da metade da taxa), planura, fluxo.
        let total: f32 = power.iter().sum::<f32>().max(1e-12);
        let centroid: f32 = power
            .iter()
            .enumerate()
            .map(|(k, p)| k as f32 * hz_per_bin * p)
            .sum::<f32>()
            / total;
        let mut acc = 0.0;
        let mut roll = nyquist;
        for (k, p) in power.iter().enumerate() {
            acc += p;
            if acc >= 0.85 * total {
                roll = k as f32 * hz_per_bin;
                break;
            }
        }
        let band = &power[1..half];
        let log_mean = band.iter().map(|p| (p + 1e-12).ln()).sum::<f32>() / band.len() as f32;
        let mean = band.iter().sum::<f32>() / band.len() as f32;
        let flatness = (log_mean.exp() / mean.max(1e-12)).min(1.0);
        let mag_sum: f32 = mag.iter().sum::<f32>().max(1e-12);
        let flux = if self.prev_mag.len() == mag.len() {
            mag.iter()
                .zip(&self.prev_mag)
                .map(|(a, b)| (a - b).max(0.0))
                .sum::<f32>()
                / mag_sum
        } else {
            0.0
        };
        self.centroid += f64::from(centroid / nyquist);
        self.rolloff += f64::from(roll / nyquist);
        self.flatness += f64::from(flatness);
        self.flux += f64::from(flux);
        self.volume.push(db);
        self.prev_mag = mag;
    }

    /// Vetor de [`DIMS`] características.
    ///
    /// # Errors
    /// [`Error::TooShort`] se a faixa tem som de menos para analisar.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn finish(self) -> Result<Vec<f32>, Error> {
        let n = self.frames.len();
        if n < MIN_FRAMES {
            return Err(Error::TooShort(n as u64 * 100));
        }
        let nf = n as f32;
        let mut out = Vec::with_capacity(DIMS);
        let means: Vec<f32> = (0..MFCC)
            .map(|c| self.frames.iter().map(|f| f[c]).sum::<f32>() / nf)
            .collect();
        out.extend_from_slice(&means);
        for (c, m) in means.iter().enumerate() {
            let var = self.frames.iter().map(|f| (f[c] - m).powi(2)).sum::<f32>() / nf;
            out.push(var.sqrt());
        }
        let nd = n as f64;
        out.push((self.centroid / nd) as f32);
        out.push((self.rolloff / nd) as f32);
        out.push((self.flatness / nd) as f32);
        out.push((self.flux / nd) as f32);
        let vm = self.volume.iter().sum::<f32>() / nf;
        let vs = (self.volume.iter().map(|v| (v - vm).powi(2)).sum::<f32>() / nf).sqrt();
        out.push(vs / 10.0);
        debug_assert_eq!(out.len(), DIMS);
        Ok(out)
    }
}

/// Vetor em bytes (`f32` little-endian) para guardar no banco.
#[must_use]
pub fn encode(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Bytes do banco → vetor.
#[must_use]
pub fn decode(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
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

    /// Ruído "brilhante" (agudos) ou um baixo grave com batida, para ter timbres bem diferentes.
    fn signal(kind: u8, rate: u32, seconds: f32, gain: f32) -> Vec<f32> {
        let mut s: u64 = 12_345;
        (0..(rate as f32 * seconds) as usize)
            .map(|i| {
                let t = i as f32 / rate as f32;
                s = s
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let noise = ((s >> 33) as f32 / (1u64 << 31) as f32) - 0.5;
                let v = if kind == 0 {
                    noise * 0.8 + 0.2 * (std::f32::consts::TAU * 5_000.0 * t).sin()
                } else {
                    let beat = if (t * 2.0).fract() < 0.1 { 1.0 } else { 0.4 };
                    beat * (std::f32::consts::TAU * 55.0 * t).sin()
                };
                v * gain
            })
            .collect()
    }

    fn vector(kind: u8, rate: u32, gain: f32) -> Vec<f32> {
        let mut b = TimbreBuilder::new(rate).unwrap();
        for chunk in signal(kind, rate, 8.0, gain).chunks(3_000) {
            b.push(chunk);
        }
        b.finish().unwrap()
    }

    fn dist(a: &[f32], b: &[f32]) -> f32 {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f32>()
            .sqrt()
    }

    #[test]
    fn same_sound_is_close_across_volume_and_sample_rate() {
        let bright = vector(0, 44_100, 1.0);
        let bright_other = vector(0, 48_000, 0.5);
        let bass = vector(1, 44_100, 1.0);
        assert_eq!(bright.len(), DIMS);
        let same = dist(&bright, &bright_other);
        let diff = dist(&bright, &bass);
        assert!(
            same * 3.0 < diff,
            "mesmo som {same}, sons diferentes {diff}"
        );
        // O centroide do ruído agudo é bem mais alto que o do baixo.
        assert!(bright[26] > bass[26] * 3.0);
    }

    #[test]
    fn silence_and_short_audio_are_rejected() {
        let mut b = TimbreBuilder::new(44_100).unwrap();
        b.push(&vec![0.0; 44_100 * 10]);
        assert!(b.finish().is_err());
        let mut b = TimbreBuilder::new(44_100).unwrap();
        b.push(&signal(0, 44_100, 0.5, 1.0));
        assert!(b.finish().is_err());
    }

    #[test]
    fn encode_round_trip() {
        let v = vec![1.5, -2.25, 0.0];
        assert_eq!(decode(&encode(&v)), v);
    }
}
