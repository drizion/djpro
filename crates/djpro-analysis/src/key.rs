//! Detecção de tom (spec §13.3, módulo "Tom"): cromagrama + perfis de tom.
//!
//! 1. Espectro em janelas de ~370 ms (FFT de 8192 pontos a 22,05 kHz), de C2 a C7.
//! 2. Cada faixa de frequência soma na sua classe de altura (C, C#, …), pesando pela distância
//!    até a nota mais próxima: o que cai entre duas notas quase não conta.
//! 3. O cromagrama médio (cada janela normalizada, silêncio ignorado) é comparado por
//!    correlação com os perfis dos 24 tons. Os perfis são os de música eletrônica (EDMA,
//!    Faraldo et al., 2016), que dão mais peso à tônica e à quinta que os de música clássica.
//!
//! A confiança mede quanto o tom vencedor se destaca do segundo colocado: tons vizinhos na
//! roda (relativo, quinta) costumam ficar perto, e eles viram as alternativas.

use djpro_core::keys::Camelot;
use rustfft::{FftPlanner, num_complex::Complex32};

use crate::Error;

/// Versão do algoritmo. Mudou → o módulo pode reanalisar.
pub const KEY_VERSION: &str = "key-1";

const FRAME: usize = 8192;
/// Faixa de notas analisada (MIDI): C2 a C7. Abaixo disso o grave borra; acima, só harmônicos.
const MIDI_LOW: f32 = 36.0;
const MIDI_HIGH: f32 = 96.0;
/// Menos que isso não dá para dizer o tom com alguma segurança.
const MIN_SECONDS: usize = 10;

/// Perfis EDMA: peso de cada grau da escala a partir da tônica.
const MAJOR: [f32; 12] = [
    0.165_195_5,
    0.047_490_26,
    0.082_930_76,
    0.066_871_12,
    0.099_946_45,
    0.092_741_23,
    0.052_944_87,
    0.131_594_76,
    0.052_189_86,
    0.074_436_53,
    0.069_407_23,
    0.064_251_5,
];
const MINOR: [f32; 12] = [
    0.172_353_48,
    0.04,
    0.076_100_9,
    0.122_108_65,
    0.055_061_31,
    0.089_273_02,
    0.049_525_31,
    0.140_755_96,
    0.074_840_36,
    0.048_834_04,
    0.070_050_12,
    0.059_238_43,
];

#[derive(Debug, Clone, PartialEq)]
pub struct KeyResult {
    pub key: Camelot,
    /// 0.0 ..= 1.0
    pub confidence: f32,
    /// Os próximos tons mais prováveis, com confiança.
    pub alternatives: Vec<(Camelot, f32)>,
    /// Cromagrama médio (C, C#, …, B), normalizado para somar 1.
    pub chroma: [f32; 12],
}

/// Classe de altura e peso de cada posição do espectro (só as que entram na faixa).
fn bin_map(rate: u32) -> Vec<(usize, usize, f32)> {
    #[allow(clippy::cast_precision_loss)]
    let hz_per_bin = rate as f32 / FRAME as f32;
    (1..FRAME / 2)
        .filter_map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let f = k as f32 * hz_per_bin;
            let midi = 69.0 + 12.0 * (f / 440.0).log2();
            if !(MIDI_LOW..=MIDI_HIGH).contains(&midi) {
                return None;
            }
            let near = midi.round();
            let w = (std::f32::consts::PI * (midi - near)).cos().powi(2);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pc = (near as i32).rem_euclid(12) as usize;
            Some((k, pc, w))
        })
        .collect()
}

/// Cromagrama médio do áudio mono.
fn chromagram(pcm: &[f32], rate: u32) -> [f32; 12] {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(FRAME);
    #[allow(clippy::cast_precision_loss)]
    let window: Vec<f32> = (0..FRAME)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FRAME - 1) as f32).cos())
        .collect();
    let map = bin_map(rate);
    let mut buf = vec![Complex32::default(); FRAME];
    let mut total = [0f32; 12];
    for frame in pcm.as_chunks::<FRAME>().0 {
        let energy: f32 = frame.iter().map(|x| x * x).sum::<f32>();
        #[allow(clippy::cast_precision_loss)]
        if energy / (FRAME as f32) < 1e-6 {
            continue; // silêncio
        }
        for ((b, &x), &w) in buf.iter_mut().zip(frame).zip(&window) {
            *b = Complex32::new(x * w, 0.0);
        }
        fft.process(&mut buf);
        let mut c = [0f32; 12];
        for &(k, pc, w) in &map {
            c[pc] += w * buf[k].norm();
        }
        let sum: f32 = c.iter().sum();
        if sum > 0.0 {
            for (t, v) in total.iter_mut().zip(c) {
                *t += v / sum;
            }
        }
    }
    let sum: f32 = total.iter().sum();
    if sum > 0.0 {
        for t in &mut total {
            *t /= sum;
        }
    }
    total
}

/// Correlação de Pearson entre o cromagrama e o perfil girado para a tônica `tonic`.
fn correlation(chroma: &[f32; 12], profile: &[f32; 12], tonic: usize) -> f32 {
    let mc = chroma.iter().sum::<f32>() / 12.0;
    let mp = profile.iter().sum::<f32>() / 12.0;
    let (mut num, mut dc, mut dp) = (0f32, 0f32, 0f32);
    for (i, &c) in chroma.iter().enumerate() {
        let p = profile[(i + 12 - tonic) % 12];
        num += (c - mc) * (p - mp);
        dc += (c - mc).powi(2);
        dp += (p - mp).powi(2);
    }
    let den = (dc * dp).sqrt();
    if den > 0.0 { num / den } else { 0.0 }
}

/// Os 24 tons ordenados do mais para o menos provável.
fn rank(chroma: &[f32; 12]) -> Vec<(Camelot, f32)> {
    let mut all: Vec<(Camelot, f32)> = (0u8..12)
        .flat_map(|t| {
            [
                (
                    Camelot::from_pitch(t, false),
                    correlation(chroma, &MAJOR, usize::from(t)),
                ),
                (
                    Camelot::from_pitch(t, true),
                    correlation(chroma, &MINOR, usize::from(t)),
                ),
            ]
        })
        .collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all
}

/// Detecta o tom do áudio mono (qualquer taxa; 22,05 kHz é o esperado).
///
/// # Errors
/// [`Error::TooShort`] com menos de 10 s de áudio ou só silêncio.
pub fn analyze(pcm: &[f32], rate: u32) -> Result<KeyResult, Error> {
    let ms = (pcm.len() as u64 * 1000) / u64::from(rate.max(1));
    if pcm.len() < MIN_SECONDS * rate as usize {
        return Err(Error::TooShort(ms));
    }
    let chroma = chromagram(pcm, rate);
    if chroma.iter().all(|&c| c == 0.0) {
        return Err(Error::TooShort(0));
    }
    let ranked = rank(&chroma);
    let (key, best) = ranked[0];
    let second = ranked[1].1;
    // Destaque sobre o segundo (0,05 já é bastante) e quão bem o perfil encaixa.
    let confidence = ((0.5 + (best - second) * 8.0).clamp(0.0, 1.0) * best.clamp(0.0, 1.0).sqrt())
        .clamp(0.0, 1.0);
    let alternatives = ranked[1..4]
        .iter()
        .map(|&(k, s)| (k, (confidence * (1.0 - (best - s) * 8.0)).clamp(0.05, 0.95)))
        .collect();
    Ok(KeyResult {
        key,
        confidence,
        alternatives,
        chroma,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_precision_loss)]
mod tests {
    use super::*;

    const RATE: u32 = 22_050;

    fn hz(midi: i32) -> f32 {
        440.0 * 2f32.powf((midi as f32 - 69.0) / 12.0)
    }

    /// Sequência de acordes (notas MIDI), 2 s cada, repetida até ~24 s, com harmônicos.
    fn progression(chords: &[&[i32]]) -> Vec<f32> {
        let per = RATE as usize * 2;
        let mut out = Vec::new();
        while out.len() < RATE as usize * 24 {
            for chord in chords {
                for i in 0..per {
                    let t = i as f32 / RATE as f32;
                    let env = (-(t * 1.5)).exp() * 0.8 + 0.2;
                    let mut s = 0.0;
                    for &n in *chord {
                        let f = hz(n);
                        for (h, a) in [(1.0, 1.0), (2.0, 0.4), (3.0, 0.2)] {
                            s += a * (2.0 * std::f32::consts::PI * f * h * t).sin();
                        }
                    }
                    out.push(s * env * 0.1);
                }
            }
        }
        out
    }

    fn key_of(chords: &[&[i32]]) -> KeyResult {
        analyze(&progression(chords), RATE).unwrap()
    }

    #[test]
    fn a_minor_cadence() {
        // i–iv–V–i em lá menor, com o baixo na tônica de cada acorde.
        let r = key_of(&[
            &[45, 57, 60, 64],
            &[50, 62, 65, 69],
            &[52, 64, 68, 71],
            &[45, 57, 60, 64],
        ]);
        assert_eq!(r.key.to_string(), "8A", "{r:?}");
        assert!(r.confidence > 0.3, "{r:?}");
        assert_eq!(r.alternatives.len(), 3);
    }

    #[test]
    fn c_major_cadence() {
        // I–IV–V–I em dó maior.
        let r = key_of(&[
            &[48, 60, 64, 67],
            &[41, 60, 65, 69],
            &[43, 59, 62, 67],
            &[48, 60, 64, 67],
        ]);
        assert_eq!(r.key.to_string(), "8B", "{r:?}");
    }

    #[test]
    fn transposed_progression_moves_the_key() {
        // A mesma cadência de lá menor, 9 semitons acima: fá sustenido menor (11A).
        let up = |c: &[i32]| c.iter().map(|n| n + 9).collect::<Vec<_>>();
        let (a, b, c) = (
            up(&[45, 57, 60, 64]),
            up(&[50, 62, 65, 69]),
            up(&[52, 64, 68, 71]),
        );
        let r = key_of(&[&a, &b, &c, &a]);
        assert_eq!(r.key.musical(), "F#m", "{r:?}");
    }

    #[test]
    fn too_short_or_silent() {
        assert!(matches!(
            analyze(&[0.1; 1000], RATE),
            Err(Error::TooShort(_))
        ));
        let silence = vec![0.0; RATE as usize * 20];
        assert!(analyze(&silence, RATE).is_err());
    }
}
