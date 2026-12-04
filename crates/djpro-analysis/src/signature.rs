//! Assinatura da faixa (spec §7.4): `audio_hash` e fingerprint calculados no **mesmo passe**
//! sobre o PCM mono decodificado, e a comparação entre fingerprints.
//!
//! - `audio_hash`: BLAKE3 das amostras mono em 16 bits. Não muda com tags, capa ou container
//!   (WAV ↔ AIFF do mesmo PCM).
//! - fingerprint: impressão acústica estilo Chromaprint. Sobrevive à conversão de formato,
//!   bitrate, sample rate e pequenas diferenças de volume.

use rusty_chromaprint::{Configuration, Fingerprinter, match_fingerprints};

use crate::Error;

/// Versão do algoritmo. Mudou → as assinaturas antigas são recalculadas.
pub const SIGNATURE_VERSION: &str = "signature-1";

/// Abaixo disto não há fingerprint confiável.
const MIN_DURATION_MS: u64 = 3_000;
/// Erro médio de bits (de 32) até o qual um trecho conta como "o mesmo".
const MAX_SEGMENT_SCORE: f64 = 8.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    /// BLAKE3 (hex) das amostras mono de 16 bits.
    pub audio_hash: String,
    pub fingerprint: Vec<u32>,
    pub duration_ms: u64,
}

/// Acumula PCM mono aos poucos, sem guardar o áudio todo na memória.
pub struct SignatureBuilder {
    hasher: blake3::Hasher,
    printer: Fingerprinter,
    rate: u32,
    samples: u64,
}

fn config() -> Configuration {
    Configuration::preset_test2()
}

impl std::fmt::Debug for SignatureBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignatureBuilder")
            .field("rate", &self.rate)
            .field("samples", &self.samples)
            .finish_non_exhaustive()
    }
}

impl SignatureBuilder {
    /// # Errors
    /// Taxa de amostragem não suportada pela fingerprint.
    pub fn new(sample_rate: u32) -> Result<Self, Error> {
        let mut printer = Fingerprinter::new(&config());
        printer
            .start(sample_rate, 1)
            .map_err(|e| Error::Fingerprint(e.to_string()))?;
        Ok(Self {
            hasher: blake3::Hasher::new(),
            printer,
            rate: sample_rate,
            samples: 0,
        })
    }

    /// Alimenta com amostras mono em `f32` (-1.0..=1.0).
    pub fn push(&mut self, mono: &[f32]) {
        #[allow(clippy::cast_possible_truncation)]
        let pcm: Vec<i16> = mono
            .iter()
            .map(|&x| (x.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16)
            .collect();
        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.hasher.update(&bytes);
        self.printer.consume(&pcm);
        self.samples += pcm.len() as u64;
    }

    /// # Errors
    /// [`Error::TooShort`] se a faixa tem menos de 3 s.
    pub fn finish(mut self) -> Result<Signature, Error> {
        let duration_ms = self.samples * 1000 / u64::from(self.rate.max(1));
        if duration_ms < MIN_DURATION_MS {
            return Err(Error::TooShort(duration_ms));
        }
        self.printer.finish();
        Ok(Signature {
            audio_hash: self.hasher.finalize().to_hex().to_string(),
            fingerprint: self.printer.fingerprint().to_vec(),
            duration_ms,
        })
    }
}

/// Quanto da faixa mais longa é "a mesma música" nas duas fingerprints (0.0 a 1.0): soma dos
/// trechos alinhados com erro baixo. A spec pede ≥ 0,9 para "Mesma música".
#[must_use]
pub fn coverage(a: &[u32], b: &[u32]) -> f32 {
    let longer = a.len().max(b.len());
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let Ok(segments) = match_fingerprints(a, b, &config()) else {
        return 0.0;
    };
    let matched: usize = segments
        .iter()
        .filter(|s| s.score <= MAX_SEGMENT_SCORE)
        .map(|s| s.items_count)
        .sum();
    #[allow(clippy::cast_precision_loss)]
    {
        (matched as f32 / longer as f32).min(1.0)
    }
}

/// Deslocamento entre duas gravações da mesma música, pelo trecho coincidente mais longo das
/// fingerprints: o instante `t` de `a` corresponde a `t + offset` em `b` (positivo = `b` começa
/// mais tarde). Precisão de um item da fingerprint (~0,12 s): serve para ouvir lado a lado (A/B),
/// não para posicionar cues. `None` se nada coincide.
#[must_use]
pub fn offset_ms(a: &[u32], b: &[u32]) -> Option<i64> {
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let cfg = config();
    let segments = match_fingerprints(a, b, &cfg).ok()?;
    let best = segments
        .iter()
        .filter(|s| s.score <= MAX_SEGMENT_SCORE)
        .max_by_key(|s| s.items_count)?;
    let diff = f64::from(best.start2(&cfg)) - f64::from(best.start1(&cfg));
    #[allow(clippy::cast_possible_truncation)]
    Some((diff * 1000.0).round() as i64)
}

/// Prefixo de 16 bits de cada item: chave barata para achar candidatos parecidos antes de
/// comparar de verdade (as conversões mudam poucos bits, e os mais altos mudam menos).
#[must_use]
pub fn prefix_keys(fp: &[u32]) -> Vec<u16> {
    #[allow(clippy::cast_possible_truncation)]
    fp.iter().map(|&x| (x >> 16) as u16).collect()
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::range_plus_one
)]
mod tests {
    use super::*;

    /// "Música" sintética: acordes que mudam a cada 0,3 s, determinados pela semente.
    fn song(seed: u64, rate: u32, seconds: f32, gain: f32) -> Vec<f32> {
        let mut s = seed;
        let mut next = || {
            s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (s >> 33) as u32
        };
        let notes: Vec<[f32; 3]> = (0..(seconds / 0.3) as usize + 1)
            .map(|_| {
                let root = 110.0 * 2f32.powf((next() % 24) as f32 / 12.0);
                [root, root * 1.25, root * 1.5]
            })
            .collect();
        (0..(rate as f32 * seconds) as usize)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let chord = notes[(t / 0.3) as usize];
                let v: f32 = chord
                    .iter()
                    .map(|f| (std::f32::consts::TAU * f * t).sin())
                    .sum();
                v / 3.0 * 0.7 * gain
            })
            .collect()
    }

    fn sig(samples: &[f32], rate: u32) -> Signature {
        let mut b = SignatureBuilder::new(rate).unwrap();
        for chunk in samples.chunks(4096) {
            b.push(chunk);
        }
        b.finish().unwrap()
    }

    #[test]
    fn same_pcm_same_hash_and_chunking_does_not_matter() {
        let a = song(1, 44_100, 12.0, 1.0);
        let one = sig(&a, 44_100);
        let mut b = SignatureBuilder::new(44_100).unwrap();
        b.push(&a);
        let whole = b.finish().unwrap();
        assert_eq!(one, whole);
        assert_ne!(
            one.audio_hash,
            sig(&song(1, 44_100, 12.0, 0.5), 44_100).audio_hash
        );
        assert!((11_990..=12_010).contains(&one.duration_ms));
    }

    #[test]
    fn same_song_matches_across_sample_rate_and_volume_but_different_songs_do_not() {
        let original = sig(&song(7, 44_100, 20.0, 1.0), 44_100);
        let resampled_quieter = sig(&song(7, 48_000, 20.0, 0.6), 48_000);
        let other = sig(&song(8, 44_100, 20.0, 1.0), 44_100);

        let same = coverage(&original.fingerprint, &resampled_quieter.fingerprint);
        let diff = coverage(&original.fingerprint, &other.fingerprint);
        assert!(same >= 0.9, "mesma música: {same}");
        assert!(diff < 0.3, "músicas diferentes: {diff}");
        assert_ne!(original.audio_hash, resampled_quieter.audio_hash);
    }

    #[test]
    fn offset_finds_the_extra_silence_at_the_start() {
        let a = song(3, 44_100, 20.0, 1.0);
        let mut b = vec![0.0; 44_100 * 2];
        b.extend_from_slice(&a);
        let (sa, sb) = (sig(&a, 44_100), sig(&b, 44_100));
        let off = offset_ms(&sa.fingerprint, &sb.fingerprint).unwrap();
        assert!((1_800..=2_200).contains(&off), "b começa 2 s depois: {off}");
        let back = offset_ms(&sb.fingerprint, &sa.fingerprint).unwrap();
        assert!((-2_200..=-1_800).contains(&back), "e o contrário: {back}");
        assert_eq!(offset_ms(&sa.fingerprint, &[]), None);
    }

    #[test]
    fn rejects_short_audio_and_empty_fingerprints_do_not_match() {
        let mut b = SignatureBuilder::new(44_100).unwrap();
        b.push(&song(1, 44_100, 1.0, 1.0));
        assert!(matches!(b.finish(), Err(Error::TooShort(_))));
        assert!(coverage(&[], &[1, 2, 3]).abs() < f32::EPSILON);
    }

    #[test]
    fn prefix_keys_take_the_high_bits() {
        assert_eq!(
            prefix_keys(&[0xABCD_1234, 0x0001_FFFF]),
            vec![0xABCD, 0x0001]
        );
    }
}
