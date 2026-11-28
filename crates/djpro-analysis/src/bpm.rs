//! Detecção de BPM (spec §13.3): fluxo espectral → autocorrelação com harmônicos → refinamento
//! por pente de batidas sobre a faixa inteira (precisão bem abaixo de 1 BPM).
//!
//! 1. Reduz a taxa para ~11 kHz (média de blocos) e calcula o STFT (1024 pontos, passo 128).
//! 2. O **fluxo espectral** (aumento de energia em escala logarítmica) forma a curva de
//!    ataques; tira-se a média local para ficar só com os picos.
//! 3. A autocorrelação da curva, somada com os harmônicos (2× e 4× o período), dá a força de
//!    cada andamento; vale o maior dentro da faixa de BPM configurada, com uma preferência
//!    leve em torno de 120 BPM para escolher entre andamentos em oitava (meio/dobro).
//! 4. O pente de batidas varre BPM e fase em volta do candidato e escolhe o que mais coincide
//!    com os ataques ao longo da faixa. A fase vira o primeiro tempo (beatgrid aproximado).
//!
//! A "faixa de BPM" é o que corrige a oitava: um drum & bass a 174 BPM precisa de 160–180, ou
//! cai em 87.

// DSP: conversões entre contagens, taxas e índices são intencionais e limitadas.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use rustfft::{FftPlanner, num_complex::Complex};

use crate::Error;

/// Versão do algoritmo. Mudou → as detecções antigas podem ser refeitas.
pub const BPM_VERSION: &str = "bpm-1";

const FFT_SIZE: usize = 1024;
const HOP: usize = 128;
const TARGET_RATE: u32 = 11_025;
/// Abaixo disto não há batidas suficientes para decidir.
const MIN_DURATION_MS: u64 = 8_000;
/// Preferência (log-gaussiana, em oitavas) por andamentos perto de 120 BPM.
const PRIOR_CENTER: f64 = 120.0;
const PRIOR_SIGMA_OCTAVES: f64 = 0.8;
/// Inclinação da conversão contraste → confiança (calibrada com faixas sintéticas e ruído).
/// Até esta frequência o fluxo recebe [`LOW_WEIGHT`].
const LOW_BAND_HZ: f64 = 150.0;
const LOW_WEIGHT: f32 = 6.0;
/// Atraso médio medido entre o centro da janela e o ataque do bumbo (faixas sintéticas).
const ATTACK_DELAY_MS: f64 = 33.0;
const CONFIDENCE_SLOPE: f64 = 0.6;

/// Faixa de BPM aceita. Quanto mais estreita, menos erros de oitava.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BpmConfig {
    pub min_bpm: f64,
    pub max_bpm: f64,
}

impl Default for BpmConfig {
    /// Cobre house, techno, funk e hip hop sem ambiguidade entre meio e dobro.
    fn default() -> Self {
        Self {
            min_bpm: 75.0,
            max_bpm: 165.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BpmResult {
    pub bpm: f64,
    /// 0.0 a 1.0: o quanto as batidas se destacam do resto da faixa.
    pub confidence: f32,
    /// Posição aproximada do primeiro tempo, em ms.
    pub first_beat_ms: f64,
}

/// Curva de fluxo espectral (um valor por passo) e a taxa dela em Hz.
fn onset_envelope(pcm: &[f32], rate: u32) -> (Vec<f32>, f64) {
    let factor = (rate / TARGET_RATE).max(1) as usize;
    let eff_rate = f64::from(rate) / factor as f64;
    let low: Vec<f32> = pcm
        .chunks(factor)
        .filter(|c| c.len() == factor)
        .map(|c| c.iter().sum::<f32>() / factor as f32)
        .collect();

    let fft = FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
    let window: Vec<f32> = (0..FFT_SIZE)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT_SIZE as f32).cos())
        .collect();
    // Só até ~4 kHz: é onde estão bumbo, caixa e a maior parte do ritmo.
    let bins = ((4_000.0 / (eff_rate / FFT_SIZE as f64)) as usize).clamp(8, FFT_SIZE / 2);

    // Graves pesam mais: o bumbo marca o tempo, e chimbais (banda larga) não devem puxar a fase.
    let low_bins = (LOW_BAND_HZ / (eff_rate / FFT_SIZE as f64)) as usize;
    let frames = low.len().saturating_sub(FFT_SIZE) / HOP + 1;
    let mut prev = vec![0f32; bins];
    let mut flux = Vec::with_capacity(frames);
    let mut buf = vec![Complex::new(0.0, 0.0); FFT_SIZE];
    for f in 0..frames {
        let start = f * HOP;
        for (i, b) in buf.iter_mut().enumerate() {
            *b = Complex::new(low.get(start + i).copied().unwrap_or(0.0) * window[i], 0.0);
        }
        fft.process(&mut buf);
        let mut sum = 0.0;
        for k in 1..bins {
            let mag = (1.0 + 1_000.0 * buf[k].norm()).ln();
            // O primeiro passo só inicializa a referência: não há ataque para comparar.
            if f > 0 {
                sum += (mag - prev[k]).max(0.0) * if k <= low_bins { LOW_WEIGHT } else { 1.0 };
            }
            prev[k] = mag;
        }
        flux.push(sum);
    }

    // Tira a média local (~0,5 s) e normaliza: ficam só os ataques.
    let frame_rate = eff_rate / HOP as f64;
    let half = ((frame_rate * 0.25) as usize).max(1);
    let mut env = vec![0f32; flux.len()];
    let mut acc: f64 = flux.iter().take(half).map(|&x| f64::from(x)).sum();
    let mut count = half.min(flux.len());
    for i in 0..flux.len() {
        if i + half < flux.len() {
            acc += f64::from(flux[i + half]);
            count += 1;
        }
        if i > half {
            acc -= f64::from(flux[i - half - 1]);
            count -= 1;
        }
        #[allow(clippy::cast_possible_truncation)]
        let mean = (acc / count.max(1) as f64) as f32;
        env[i] = (flux[i] - mean).max(0.0);
    }
    let sd = (env.iter().map(|x| x * x).sum::<f32>() / env.len().max(1) as f32).sqrt();
    if sd > 1e-9 {
        for x in &mut env {
            *x /= sd;
        }
    }
    (env, frame_rate)
}

/// Pontuação do pente: média da curva nas posições `phase + k * period`.
fn comb(env: &[f32], period: f64, phase: f64) -> f64 {
    let mut sum = 0.0;
    let mut n = 0u32;
    let mut pos = phase;
    while pos < env.len() as f64 - 1.0 {
        let i = pos as usize;
        let frac = (pos - i as f64) as f32;
        let v = env[i] + (env[i + 1] - env[i]) * frac;
        sum += f64::from(v);
        n += 1;
        pos += period;
    }
    if n == 0 { 0.0 } else { sum / f64::from(n) }
}

/// Melhor pente (maior média) para um andamento, varrendo as fases com o passo dado.
/// Devolve (pontuação, fase em passos).
fn best_phase(env: &[f32], bpm: f64, frame_rate: f64, phase_step: f64) -> (f64, f64) {
    let period = frame_rate * 60.0 / bpm;
    let mut best = (f64::MIN, 0.0);
    let mut phase = 0.0;
    while phase < period {
        let s = comb(env, period, phase);
        if s > best.0 {
            best = (s, phase);
        }
        phase += phase_step;
    }
    best
}

/// Estima o BPM de uma faixa a partir do PCM mono.
///
/// # Errors
/// [`Error::TooShort`] para faixas com menos de 8 s.
pub fn analyze(pcm: &[f32], sample_rate: u32, cfg: &BpmConfig) -> Result<BpmResult, Error> {
    let duration_ms = pcm.len() as u64 * 1000 / u64::from(sample_rate.max(1));
    if duration_ms < MIN_DURATION_MS {
        return Err(Error::TooShort(duration_ms));
    }
    let (env, fr) = onset_envelope(pcm, sample_rate);

    // 1. Busca grossa: o pente de batidas (com a melhor fase) em cada andamento da faixa, com
    //    uma preferência leve por perto de 120 BPM para decidir entre meio e dobro.
    let mut best = (cfg.min_bpm, f64::MIN);
    let mut background = Vec::new();
    let mut bpm = cfg.min_bpm;
    while bpm <= cfg.max_bpm {
        // O andamento verdadeiro também faz o dobro (subdivisões) e a metade (compasso) baterem;
        // um falso, como 2/3 do andamento, não: isso desfaz a confusão de tercinas.
        let (own, _) = best_phase(&env, bpm, fr, 1.0);
        let (double, _) = best_phase(&env, bpm * 2.0, fr, 1.0);
        let (half, _) = best_phase(&env, bpm / 2.0, fr, 1.0);
        let score = own + 0.5 * double + 0.25 * half;
        background.push(own);
        let prior = (-0.5 * ((bpm / PRIOR_CENTER).log2() / PRIOR_SIGMA_OCTAVES).powi(2)).exp();
        let weighted = score * (0.7 + 0.3 * prior);
        if weighted > best.1 {
            best = (bpm, weighted);
        }
        bpm += 0.5;
    }

    // 2. Refinamento fino em volta do candidato, com fase em meio passo.
    let (mut top_bpm, mut top_phase, mut top_score) = (best.0, 0.0, f64::MIN);
    let mut candidate = (best.0 - 1.0).max(cfg.min_bpm * 0.99);
    let end = (best.0 + 1.0).min(cfg.max_bpm * 1.01);
    while candidate <= end {
        let (score, phase) = best_phase(&env, candidate, fr, 0.5);
        if score > top_score {
            (top_bpm, top_phase, top_score) = (candidate, phase, score);
        }
        candidate += 0.05;
    }

    // 3. Confiança: o quanto o melhor andamento se destaca dos demais. Com ruído (ou música sem
    //    pulso) todos os andamentos pontuam parecido e o contraste fica perto de 1.
    let mean_bg = background.iter().sum::<f64>() / background.len().max(1) as f64;
    let contrast = if mean_bg > 1e-9 {
        top_score / mean_bg
    } else {
        1.0
    };
    #[allow(clippy::cast_possible_truncation)]
    let confidence = (1.0 - (-(contrast - 1.0) * CONFIDENCE_SLOPE).exp()).clamp(0.0, 1.0) as f32;

    // O fluxo é máximo quando o ataque está no centro da janela: meia janela depois do passo.
    let first_beat_ms =
        (top_phase / fr + (FFT_SIZE as f64 / 2.0) / (fr * HOP as f64)) * 1000.0 + ATTACK_DELAY_MS;
    Ok(BpmResult {
        bpm: (top_bpm * 100.0).round() / 100.0,
        confidence,
        first_beat_ms: first_beat_ms.max(0.0),
    })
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

    const RATE: u32 = 44_100;

    /// Faixa sintética 4/4: bumbo em todo tempo, caixa nos tempos 2 e 4, chimbal nos
    /// contratempos. `offset` é o instante do primeiro bumbo.
    fn track(bpm: f64, seconds: f64, offset: f64) -> Vec<f32> {
        let n = (f64::from(RATE) * seconds) as usize;
        let mut out = vec![0f32; n];
        let mut seed = 12_345u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 8_388_608.0 - 1.0
        };
        let beat = 60.0 / bpm;
        let mut k = 0u32;
        loop {
            let t = offset + f64::from(k) * beat;
            if t >= seconds {
                break;
            }
            let at = (t * f64::from(RATE)) as usize;
            // Bumbo: seno de 55 Hz com decaimento.
            for i in 0..(0.12 * f64::from(RATE)) as usize {
                if let Some(s) = out.get_mut(at + i) {
                    let tt = i as f32 / RATE as f32;
                    *s += (std::f32::consts::TAU * 55.0 * tt).sin() * (-tt * 30.0).exp() * 0.8;
                }
            }
            if k % 2 == 1 {
                for i in 0..(0.08 * f64::from(RATE)) as usize {
                    if let Some(s) = out.get_mut(at + i) {
                        *s += noise() * (-(i as f32) / 900.0).exp() * 0.4;
                    }
                }
            }
            // Chimbal no contratempo.
            let off_at = ((t + beat / 2.0) * f64::from(RATE)) as usize;
            for i in 0..(0.02 * f64::from(RATE)) as usize {
                if let Some(s) = out.get_mut(off_at + i) {
                    *s += noise() * (-(i as f32) / 250.0).exp() * 0.2;
                }
            }
            k += 1;
        }
        out
    }

    fn bpm_of(pcm: &[f32], cfg: &BpmConfig) -> BpmResult {
        analyze(pcm, RATE, cfg).unwrap()
    }

    #[test]
    fn finds_common_dance_tempos_within_a_bpm() {
        for bpm in [
            90.0, 100.0, 105.0, 118.0, 125.0, 128.0, 132.0, 136.0, 140.0, 145.0,
        ] {
            let r = bpm_of(&track(bpm, 40.0, 0.2), &BpmConfig::default());
            assert!((r.bpm - bpm).abs() < 0.6, "esperado {bpm}, veio {}", r.bpm);
            assert!(r.confidence > 0.5, "confiança {} para {bpm}", r.confidence);
        }
    }

    #[test]
    fn range_decides_the_octave() {
        let pcm = track(174.0, 40.0, 0.1);
        let dnb = bpm_of(
            &pcm,
            &BpmConfig {
                min_bpm: 160.0,
                max_bpm: 180.0,
            },
        );
        assert!((dnb.bpm - 174.0).abs() < 0.8, "drum & bass: {}", dnb.bpm);
        let default = bpm_of(&pcm, &BpmConfig::default());
        assert!(
            (default.bpm - 87.0).abs() < 0.8 || (default.bpm - 174.0).abs() < 0.8,
            "sem faixa própria, o resultado é 87 ou 174, veio {}",
            default.bpm
        );
    }

    #[test]
    fn first_beat_follows_the_offset() {
        let bpm = 126.0;
        let period_ms = 60_000.0 / bpm;
        for offset in [0.0, 0.15, 0.31] {
            let r = bpm_of(&track(bpm, 30.0, offset), &BpmConfig::default());
            let expected = offset * 1000.0;
            // Distância circular dentro de um período, com tolerância de 25 ms.
            let d = (r.first_beat_ms - expected).rem_euclid(period_ms);
            let d = d.min(period_ms - d);
            assert!(
                d < 25.0,
                "offset {offset}: primeiro tempo em {} ms",
                r.first_beat_ms
            );
        }
    }

    #[test]
    fn noise_has_low_confidence_and_short_audio_is_rejected() {
        let mut seed = 99u32;
        let noise: Vec<f32> = (0..RATE as usize * 30)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 0.3
            })
            .collect();
        let r = bpm_of(&noise, &BpmConfig::default());
        let beat = bpm_of(&track(125.0, 30.0, 0.0), &BpmConfig::default());
        assert!(
            r.confidence < beat.confidence,
            "{} vs {}",
            r.confidence,
            beat.confidence
        );
        assert!(r.confidence < 0.5, "ruído: {}", r.confidence);

        let short = vec![0f32; RATE as usize * 3];
        assert!(matches!(
            analyze(&short, RATE, &BpmConfig::default()),
            Err(Error::TooShort(_))
        ));
    }

    #[test]
    fn other_sample_rates_work() {
        // 48 kHz: reamostra a faixa de 44,1 kHz por repetição simples só para mudar a taxa.
        let base = track(124.0, 30.0, 0.0);
        let ratio = 48_000.0 / f64::from(RATE);
        let up: Vec<f32> = (0..(base.len() as f64 * ratio) as usize)
            .map(|i| base[(i as f64 / ratio) as usize])
            .collect();
        let r = analyze(&up, 48_000, &BpmConfig::default()).unwrap();
        assert!((r.bpm - 124.0).abs() < 0.6, "{}", r.bpm);
    }
}
