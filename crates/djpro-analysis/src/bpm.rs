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
//! 5. **Compasso e frase**: com a grade de batidas pronta, descobre-se qual batida é o tempo 1.
//!    Cada batida recebe uma pontuação de "novidade" (o quanto o espectro depois dela difere
//!    do de antes, em janelas de 1 compasso e de 4 compassos) e de energia nos graves. Os
//!    inícios de compasso e de frase de 16 tempos são onde o som muda mais e o grave bate mais
//!    forte; vence o alinhamento (0–15) com a maior evidência somada.
//!
//! 6. **Ajuste fino do ataque**: o STFT enxerga o ataque só com passo de ~11 ms, e o erro da grade
//!    grossa varia de 10 a 30 ms conforme o timbre do bumbo. Por isso soma-se a subida da
//!    envoltória do grave (1 ms de resolução) em volta das batidas da grade; o pico da soma é onde o
//!    ataque realmente começa, e o desvio até a grade é somado a ela.
//!
//! A "faixa de BPM" é o que corrige a oitava: um drum & bass a 174 BPM precisa de 160–180, ou
//! cai em 87.

// DSP: conversões entre contagens, taxas e índices são intencionais e limitadas.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use rustfft::{FftPlanner, num_complex::Complex};

use crate::Error;

/// Versão do algoritmo. Mudou → as detecções antigas podem ser refeitas.
pub const BPM_VERSION: &str = "bpm-4";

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
/// Ajuste fino do ataque, no domínio do tempo: o bumbo é isolado até esta frequência.
const KICK_LOW_HZ: f64 = 150.0;
/// A subida do ataque é medida pela diferença da envoltória neste intervalo.
const RISE_LAG_MS: f64 = 3.0;
/// Do ponto de subida mais íngreme até o começo do ataque (a borda esquerda da onda, onde o DJ e o
/// Rekordbox desenham a linha da grade). Calibrado num MP3 cujo primeiro bumbo começa numa
/// amostra conhecida (25,1 ms, o atraso do codificador).
const RISE_TO_START_MS: f64 = 6.5;
/// Em volta de cada batida da grade grossa, até onde procurar o ataque.
const REFINE_WINDOW_MS: f64 = 60.0;
/// Corte (Hz) da envoltória larga do ajuste fino, que enxerga também caixa, palma e corpo da batida.
const BROAD_HZ: f64 = 3_000.0;
/// Se o ataque no grave vem mais de tantos ms depois do ataque largo, o grave tem subida lenta.
const SLOW_BASS_MS: f64 = 10.0;
/// Maior deslocamento que o ajuste fino aplica.
const REFINE_MAX_SHIFT_MS: f64 = 50.0;
/// Mínimo de batidas com ataque claro para medir.
const REFINE_MIN_BEATS: usize = 12;
/// O pico das subidas somadas precisa passar a média da janela por este fator para valer como ataque.
const REFINE_MIN_PEAK_RATIO: f64 = 1.5;
/// Fração do pico máximo que um pico anterior precisa ter para ser o começo do ataque.
const REFINE_FIRST_LOBE: f64 = 0.55;
const CONFIDENCE_SLOPE: f64 = 0.6;
/// Faixas de frequência (Hz) em que a energia é resumida para achar compasso e frase.
const BAND_EDGES_HZ: [f64; 6] = [0.0, 150.0, 400.0, 1_000.0, 2_500.0, 4_000.0];
const BANDS: usize = 5;
/// Peso de cada faixa na novidade: graves e médios graves (bumbo, baixo) decidem mais.
const BAND_WEIGHT: [f32; BANDS] = [2.0, 1.5, 1.0, 0.7, 0.4];
/// Quanto antes de zero um tempo 1 ainda conta como o do início do arquivo.
const EDGE_SLACK_MS: f64 = 120.0;
const BEATS_PER_BAR: usize = 4;
const BEATS_PER_PHRASE: usize = 16;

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
    /// Primeiro **tempo 1 de compasso** (downbeat) da faixa, em ms.
    pub first_beat_ms: f64,
    /// Início de uma frase de 16 tempos (4 compassos), em ms; `None` se a faixa é curta demais.
    pub phrase_start_ms: Option<f64>,
    /// Outros andamentos plausíveis (BPM, confiança), do mais ao menos provável. Úteis quando a
    /// confiança é baixa: o DJ escolhe o certo.
    pub alternatives: Vec<(f64, f32)>,
}

/// Curva de fluxo espectral (um valor por passo) e a taxa dela em Hz.
fn onset_envelope(pcm: &[f32], rate: u32) -> (Vec<f32>, f64, Vec<[f32; BANDS]>) {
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
    let bin_hz = eff_rate / FFT_SIZE as f64;
    let band_of = |k: usize| -> Option<usize> {
        let hz = k as f64 * bin_hz;
        (0..BANDS).find(|&b| hz >= BAND_EDGES_HZ[b] && hz < BAND_EDGES_HZ[b + 1])
    };
    let mut band_count = [0f32; BANDS];
    for k in 1..bins {
        if let Some(b) = band_of(k) {
            band_count[b] += 1.0;
        }
    }
    let mut bands = Vec::with_capacity(frames);
    let mut buf = vec![Complex::new(0.0, 0.0); FFT_SIZE];
    for f in 0..frames {
        let start = f * HOP;
        for (i, b) in buf.iter_mut().enumerate() {
            *b = Complex::new(low.get(start + i).copied().unwrap_or(0.0) * window[i], 0.0);
        }
        fft.process(&mut buf);
        let mut sum = 0.0;
        let mut band = [0f32; BANDS];
        for k in 1..bins {
            let mag = (1.0 + 1_000.0 * buf[k].norm()).ln();
            if let Some(b) = band_of(k) {
                band[b] += mag;
            }
            // O primeiro passo só inicializa a referência: não há ataque para comparar.
            if f > 0 {
                sum += (mag - prev[k]).max(0.0) * if k <= low_bins { LOW_WEIGHT } else { 1.0 };
            }
            prev[k] = mag;
        }
        flux.push(sum);
        for (b, v) in band.iter_mut().enumerate() {
            *v /= band_count[b].max(1.0);
        }
        bands.push(band);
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
    (env, frame_rate, bands)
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

/// Soma acumulada por faixa, para médias de qualquer intervalo em tempo constante.
fn prefix_sums(bands: &[[f32; BANDS]]) -> Vec<[f64; BANDS]> {
    let mut out = Vec::with_capacity(bands.len() + 1);
    let mut acc = [0f64; BANDS];
    out.push(acc);
    for f in bands {
        for (a, v) in acc.iter_mut().zip(f) {
            *a += f64::from(*v);
        }
        out.push(acc);
    }
    out
}

fn band_mean(pre: &[[f64; BANDS]], from: usize, to: usize) -> [f64; BANDS] {
    let to = to.min(pre.len() - 1);
    let from = from.min(to);
    let n = (to - from).max(1) as f64;
    let mut m = [0f64; BANDS];
    for (b, v) in m.iter_mut().enumerate() {
        *v = (pre[to][b] - pre[from][b]) / n;
    }
    m
}

/// (valor − média) / desvio; tudo zero se não há variação.
fn zscore(v: &[f64]) -> Vec<f64> {
    let n = v.len().max(1) as f64;
    let mean = v.iter().sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt();
    if sd < 1e-9 {
        vec![0.0; v.len()]
    } else {
        v.iter().map(|x| (x - mean) / sd).collect()
    }
}

/// Média por classe de resto `n % modulo` (`None` se alguma classe tem menos de `min_samples`).
fn mean_by_residue(values: &[Option<f64>], modulo: usize, min_samples: usize) -> Option<Vec<f64>> {
    let mut sum = vec![0.0; modulo];
    let mut cnt = vec![0usize; modulo];
    for (n, v) in values.iter().enumerate() {
        if let Some(v) = v {
            sum[n % modulo] += v;
            cnt[n % modulo] += 1;
        }
    }
    if cnt.iter().any(|&c| c < min_samples) {
        return None;
    }
    Some(sum.iter().zip(&cnt).map(|(s, &c)| s / c as f64).collect())
}

/// Índices (entre as batidas numeradas desde 0) do tempo 1 do compasso e do início de frase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Downbeat {
    /// 0..4: a batida `n` é tempo 1 quando `n % 4 == bar`.
    bar: usize,
    /// 0..16: a batida `n` abre uma frase quando `n % 16 == phrase`.
    phrase: Option<usize>,
}

/// Escolhe qual batida é o tempo 1 olhando a faixa inteira (veja o item 5 do cabeçalho).
fn find_downbeat(bands: &[[f32; BANDS]], period: f64, phase: f64) -> Downbeat {
    let pre = prefix_sums(bands);
    let beats = if period > 0.0 {
        ((bands.len() as f64 - phase) / period).floor().max(0.0) as usize
    } else {
        0
    };
    let at = |n: usize| (phase + n as f64 * period).round().max(0.0) as usize;
    // Novidade na batida `n`: diferença ponderada entre as `w` batidas depois e as `w` antes.
    let novelty = |w: usize| -> Vec<Option<f64>> {
        (0..beats)
            .map(|n| {
                if n < w || n + w > beats {
                    return None;
                }
                let before = band_mean(&pre, at(n - w), at(n));
                let after = band_mean(&pre, at(n), at(n + w));
                Some(
                    (0..BANDS)
                        .map(|b| f64::from(BAND_WEIGHT[b]) * (after[b] - before[b]).abs())
                        .sum(),
                )
            })
            .collect()
    };
    // Grave logo após a batida (o bumbo/baixo do tempo 1 costuma ser o mais forte do compasso).
    let low: Vec<Option<f64>> = (0..beats)
        .map(|n| {
            let m = band_mean(&pre, at(n), at(n) + (period * 0.5) as usize + 1);
            Some(m[0] + 0.5 * m[1])
        })
        .collect();

    let z_nov = mean_by_residue(&novelty(BEATS_PER_BAR), BEATS_PER_BAR, 2).map(|v| zscore(&v));
    let z_low = mean_by_residue(&low, BEATS_PER_BAR, 2).map(|v| zscore(&v));
    let bar_score = |q: usize| -> f64 {
        z_nov.as_ref().map_or(0.0, |z| z[q]) + 0.5 * z_low.as_ref().map_or(0.0, |z| z[q])
    };

    // Frase: precisa de dados suficientes em cada um dos 16 alinhamentos.
    let phrase_nov = mean_by_residue(&novelty(BEATS_PER_PHRASE), BEATS_PER_PHRASE, 1)
        .or_else(|| mean_by_residue(&novelty(BEATS_PER_PHRASE / 2), BEATS_PER_PHRASE, 2));
    if let Some(pn) = phrase_nov {
        let zp = zscore(&pn);
        // Mudanças pontuais (prato, entrada de baixo) aparecem melhor na janela de 1 compasso.
        let zq = mean_by_residue(&novelty(BEATS_PER_BAR), BEATS_PER_PHRASE, 1)
            .map_or_else(|| vec![0.0; BEATS_PER_PHRASE], |v| zscore(&v));
        // Pratos e entradas de baixo no começo da frase deixam o primeiro tempo mais cheio.
        let loud: Vec<Option<f64>> = (0..beats)
            .map(|n| {
                let m = band_mean(&pre, at(n), at(n) + period as usize + 1);
                Some(m.iter().sum())
            })
            .collect();
        let ze = mean_by_residue(&loud, BEATS_PER_PHRASE, 1)
            .map_or_else(|| vec![0.0; BEATS_PER_PHRASE], |v| zscore(&v));
        let score = |p: usize| zp[p] + zq[p] + ze[p] + 0.8 * bar_score(p % BEATS_PER_BAR);
        let best = (0..BEATS_PER_PHRASE)
            .max_by(|&a, &b| score(a).total_cmp(&score(b)))
            .unwrap_or(0);
        return Downbeat {
            bar: best % BEATS_PER_BAR,
            phrase: Some(best),
        };
    }
    let bar = (0..BEATS_PER_BAR)
        .max_by(|&a, &b| bar_score(a).total_cmp(&bar_score(b)))
        .unwrap_or(0);
    Downbeat { bar, phrase: None }
}

/// Quão perto (em fração) de um BPM descartado um candidato ainda conta como o mesmo.
const EXCLUDE_TOLERANCE: f64 = 0.03;
/// Separação mínima (fração) entre andamentos sugeridos como alternativas.
const ALTERNATIVE_SPACING: f64 = 0.06;
const MAX_ALTERNATIVES: usize = 3;
/// BPMs favoritos do DJ: quanto a pontuação de um andamento perto de um favorito sobe (no máximo).
const FAVORITE_BOOST: f64 = 0.15;
/// Largura (fração do andamento) em que o favorito ainda ajuda; fora disso a ajuda some.
const FAVORITE_WIDTH: f64 = 0.015;
/// Se o resultado cai a menos disto (em BPM) de um favorito, vira exatamente o favorito.
const FAVORITE_SNAP_BPM: f64 = 0.15;

/// Multiplicador de pontuação de um andamento: 1,0 longe dos favoritos até `1 + FAVORITE_BOOST` em
/// cima de um. É só um desempate favorável; um andamento fraco não vira o escolhido por isso.
fn favorite_factor(bpm: f64, favorites: &[f64]) -> f64 {
    let w = favorites
        .iter()
        .map(|&f| (-0.5 * ((bpm - f) / (f * FAVORITE_WIDTH)).powi(2)).exp())
        .fold(0.0, f64::max);
    1.0 + FAVORITE_BOOST * w
}

fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= b * tolerance
}
/// Envoltória do grave (passa-baixas de 2 polos, retificada, média de ~1 ms) a ~11 kHz, e a taxa
/// dela em Hz. É nela que se enxerga o começo do ataque do bumbo com precisão de milissegundos,
/// muito mais fina que o passo de 11,6 ms do STFT.
fn kick_envelope(pcm: &[f32], rate: u32, cutoff_hz: f64) -> (Vec<f32>, f64) {
    let factor = (rate / TARGET_RATE).max(1) as usize;
    let eff_rate = f64::from(rate) / factor as f64;
    let a = 1.0 - (-std::f64::consts::TAU * cutoff_hz / eff_rate).exp();
    let (mut y1, mut y2) = (0.0f64, 0.0f64);
    let rectified: Vec<f32> = pcm
        .chunks_exact(factor)
        .map(|c| {
            let x = f64::from(c.iter().sum::<f32>()) / factor as f64;
            y1 += a * (x - y1);
            y2 += a * (y1 - y2);
            y2.abs() as f32
        })
        .collect();
    let win = ((eff_rate / 1000.0).round() as usize).max(1);
    let mut acc = 0f32;
    let env = rectified
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            acc += v;
            if i >= win {
                acc -= rectified[i - win];
            }
            acc / win as f32
        })
        .collect();
    (env, eff_rate)
}

/// Quanto (ms, com sinal) somar à grade grossa para ela bater com o começo do ataque do bumbo.
///
/// Em volta de cada batida da grade, a subida da envoltória do grave é normalizada pelo seu máximo
/// local e **somada** alinhada à grade (cada batida pesa igual): onde há bumbo no tempo, as
/// subidas se reforçam no mesmo ponto; baixos e síncopes fora do tempo se espalham. O pico da soma
/// é o ataque. Sem pico claro (faixa sem bumbo marcado) ou colado na borda da janela, devolve 0 e
/// fica a grade grossa. O deslocamento é limitado: um engano nunca passa de [`REFINE_MAX_SHIFT_MS`].
fn attack_delta_ms(pcm: &[f32], rate: u32, beats_ms: &[f64], cutoff_hz: f64) -> Option<f64> {
    if beats_ms.len() < REFINE_MIN_BEATS {
        return None;
    }
    let (env, env_rate) = kick_envelope(pcm, rate, cutoff_hz);
    let per_ms = env_rate / 1000.0;
    let lag = ((RISE_LAG_MS * per_ms).round() as usize).max(1);
    let half = (REFINE_WINDOW_MS * per_ms).round() as usize;
    let mut folded = vec![0f64; 2 * half + 1];
    let mut used = 0usize;
    for &t in beats_ms {
        let center = (t * per_ms).round() as usize;
        if center < half + lag || center + half >= env.len() {
            continue;
        }
        let rises: Vec<f32> = (0..=2 * half)
            .map(|j| (env[center - half + j] - env[center - half + j - lag]).max(0.0))
            .collect();
        let top = rises.iter().copied().fold(0.0, f32::max);
        if top <= 1e-9 {
            continue;
        }
        for (f, r) in folded.iter_mut().zip(&rises) {
            *f += f64::from(r / top);
        }
        used += 1;
    }
    if used < REFINE_MIN_BEATS {
        return None;
    }
    let mean = folded.iter().sum::<f64>() / folded.len() as f64;
    let (at, peak) = folded
        .iter()
        .copied()
        .enumerate()
        .fold((0, f64::MIN), |b, (j, v)| if v > b.1 { (j, v) } else { b });
    // Um bumbo tem vários lóbulos (corpo grave oscilando): vale o primeiro pico quase tão forte
    // quanto o maior, que é onde o ataque começa; o maior pode ser um lóbulo posterior.
    let at = (0..folded.len())
        .find(|&j| {
            let around = &folded[j.saturating_sub(lag)..=(j + lag).min(folded.len() - 1)];
            folded[j] >= REFINE_FIRST_LOBE * peak
                && folded[j] >= around.iter().copied().fold(0.0, f64::max)
        })
        .unwrap_or(at);
    let delta = (at as f64 - lag as f64 / 2.0) / per_ms - REFINE_WINDOW_MS - RISE_TO_START_MS;
    if peak < REFINE_MIN_PEAK_RATIO * mean || delta.abs() > 0.9 * REFINE_WINDOW_MS {
        return None;
    }
    Some(delta)
}

/// Quanto (ms, com sinal) somar à grade grossa para ela bater com o começo do ataque.
///
/// Mede-se o ataque no grave (bumbo) e na faixa larga. Se o grave chega bem depois do ataque
/// largo, é um grave de subida lenta (baixo sintetizado rolando sob a batida): vale o ataque largo,
/// que é o que se ouve como "a batida". Fora isso vale o grave, que tem a calibração fina do bumbo.
fn attack_correction_ms(pcm: &[f32], rate: u32, beats_ms: &[f64]) -> f64 {
    let low = attack_delta_ms(pcm, rate, beats_ms, KICK_LOW_HZ);
    let broad = attack_delta_ms(pcm, rate, beats_ms, BROAD_HZ);
    let delta = match (low, broad) {
        (Some(l), Some(b)) if l - b > SLOW_BASS_MS => b,
        (Some(l), _) => l,
        (None, b) => b.unwrap_or(0.0),
    };
    delta.clamp(-REFINE_MAX_SHIFT_MS, REFINE_MAX_SHIFT_MS)
}

/// Estima o BPM de uma faixa a partir do PCM mono.
///
/// # Errors
/// [`Error::TooShort`] para faixas com menos de 8 s.
pub fn analyze(pcm: &[f32], sample_rate: u32, cfg: &BpmConfig) -> Result<BpmResult, Error> {
    analyze_excluding(pcm, sample_rate, cfg, &[])
}

/// Como [`analyze`], mas ignora andamentos perto dos de `exclude` (3%): é a "reanálise" depois
/// que o usuário recusou um resultado, e devolve o melhor andamento *diferente* deles.
///
/// # Errors
/// [`Error::TooShort`] para faixas com menos de 8 s.
pub fn analyze_excluding(
    pcm: &[f32],
    sample_rate: u32,
    cfg: &BpmConfig,
    exclude: &[f64],
) -> Result<BpmResult, Error> {
    analyze_with(pcm, sample_rate, cfg, exclude, &[])
}

/// Como [`analyze_excluding`], também com os BPMs **favoritos** do DJ: andamentos perto deles
/// ganham um pequeno bônus (desempate entre candidatos parecidos, como 98 e 130), um resultado a
/// menos de 0,15 BPM de um favorito é ajustado para ele e os favoritos viram alternativas.
///
/// # Errors
/// [`Error::TooShort`] para faixas com menos de 8 s.
#[allow(clippy::too_many_lines)]
pub fn analyze_with(
    pcm: &[f32],
    sample_rate: u32,
    cfg: &BpmConfig,
    exclude: &[f64],
    favorites: &[f64],
) -> Result<BpmResult, Error> {
    let excluded = |bpm: f64| exclude.iter().any(|&e| near(bpm, e, EXCLUDE_TOLERANCE));
    let duration_ms = pcm.len() as u64 * 1000 / u64::from(sample_rate.max(1));
    if duration_ms < MIN_DURATION_MS {
        return Err(Error::TooShort(duration_ms));
    }
    let (env, fr, bands) = onset_envelope(pcm, sample_rate);

    // 1. Busca grossa: o pente de batidas (com a melhor fase) em cada andamento da faixa, com
    //    uma preferência leve por perto de 120 BPM para decidir entre meio e dobro.
    let mut best = (cfg.min_bpm, f64::MIN);
    let mut background = Vec::new();
    let mut curve: Vec<(f64, f64)> = Vec::new();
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
        let weighted = score * (0.7 + 0.3 * prior) * favorite_factor(bpm, favorites);
        curve.push((bpm, weighted));
        if !excluded(bpm) && weighted > best.1 {
            best = (bpm, weighted);
        }
        bpm += 0.5;
    }

    // 2. Refinamento fino em volta do candidato, com fase em meio passo.
    let (mut top_bpm, mut top_phase, mut top_score) = (best.0, 0.0, f64::MIN);
    let mut candidate = (best.0 - 1.0).max(cfg.min_bpm * 0.99);
    let end = (best.0 + 1.0).min(cfg.max_bpm * 1.01);
    while candidate <= end {
        if excluded(candidate) {
            candidate += 0.05;
            continue;
        }
        let (score, phase) = best_phase(&env, candidate, fr, 0.5);
        if score > top_score {
            (top_bpm, top_phase, top_score) = (candidate, phase, score);
        }
        candidate += 0.05;
    }

    // Perto de um favorito, o resultado é o favorito (mesmo valor exato em toda a biblioteca).
    if let Some(&fav) = favorites
        .iter()
        .find(|&&f| (top_bpm - f).abs() <= FAVORITE_SNAP_BPM)
    {
        top_bpm = fav;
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

    // Alternativas: os outros picos da curva, longe do escolhido e entre si.
    let mut alternatives = alternative_peaks(&curve, top_bpm, best.1, confidence, &excluded);
    // Os favoritos dentro da faixa viram alternativas (no lugar de um pico vizinho, se houver), com
    // a força que têm na curva.
    for &fav in favorites {
        if !(cfg.min_bpm..=cfg.max_bpm).contains(&fav)
            || near(fav, top_bpm, ALTERNATIVE_SPACING)
            || excluded(fav)
        {
            continue;
        }
        let nearest = curve
            .iter()
            .min_by(|x, y| (x.0 - fav).abs().total_cmp(&(y.0 - fav).abs()))
            .map_or(0.0, |c| c.1);
        let ratio = if best.1 > 1e-9 {
            (nearest / best.1).min(1.0)
        } else {
            0.0
        };
        let peak = alternatives
            .iter()
            .filter(|&&(o, _)| near(fav, o, ALTERNATIVE_SPACING))
            .map(|&(_, c)| c)
            .fold(0.0_f32, f32::max);
        alternatives.retain(|&(o, _)| !near(fav, o, ALTERNATIVE_SPACING));
        alternatives.push((fav, (confidence * ratio as f32).max(peak)));
    }
    alternatives.sort_by(|a, b| b.1.total_cmp(&a.1));

    // 4. Qual batida é o tempo 1 (compasso) e onde começam as frases.
    let period = fr * 60.0 / top_bpm;
    let down = find_downbeat(&bands, period, top_phase);
    // O fluxo é máximo quando o ataque está no centro da janela: meia janela depois do passo.
    let coarse_ms = |n: i64| {
        let frame = top_phase + n as f64 * period;
        (frame / fr + (FFT_SIZE as f64 / 2.0) / (fr * HOP as f64)) * 1000.0 + ATTACK_DELAY_MS
    };
    // A grade grossa erra de 10 a 30 ms conforme o timbre do bumbo: mede-se o começo do ataque nas
    // batidas da grade e soma-se o desvio.
    let beats_ms: Vec<f64> = (0..=(duration_ms / 60).max(1) as i64)
        .map(coarse_ms)
        .take_while(|&t| t < duration_ms as f64 - REFINE_WINDOW_MS)
        .filter(|&t| t > REFINE_WINDOW_MS)
        .collect();
    let correction = attack_correction_ms(pcm, sample_rate, &beats_ms);
    let to_ms = |n: i64| coarse_ms(n) + correction;
    // O alinhamento vale para toda a faixa, inclusive antes da primeira batida medida: pega o
    // primeiro tempo 1 (e a primeira frase) que cai no início do arquivo. Uma folga pequena
    // aceita a faixa que começa no tempo 1 com o ataque colado no zero.
    let earliest = |residue: usize, modulo: usize| {
        let mut n = residue as i64 - modulo as i64;
        while to_ms(n) < -EDGE_SLACK_MS {
            n += modulo as i64;
        }
        to_ms(n)
    };
    Ok(BpmResult {
        bpm: (top_bpm * 100.0).round() / 100.0,
        confidence,
        first_beat_ms: earliest(down.bar, BEATS_PER_BAR),
        phrase_start_ms: down.phrase.map(|p| earliest(p, BEATS_PER_PHRASE)),
        alternatives,
    })
}

/// Picos locais da curva de pontuação (fora do andamento escolhido), com a confiança do escolhido
/// proporcional à força relativa de cada pico.
fn alternative_peaks(
    curve: &[(f64, f64)],
    chosen: f64,
    best_score: f64,
    confidence: f32,
    excluded: &dyn Fn(f64) -> bool,
) -> Vec<(f64, f32)> {
    let mut peaks: Vec<(f64, f64)> = (1..curve.len().saturating_sub(1))
        .filter(|&i| curve[i].1 >= curve[i - 1].1 && curve[i].1 > curve[i + 1].1)
        .map(|i| curve[i])
        .filter(|&(b, _)| !near(b, chosen, ALTERNATIVE_SPACING) && !excluded(b))
        .collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out: Vec<(f64, f32)> = Vec::new();
    for (bpm, score) in peaks {
        if out.iter().any(|&(o, _)| near(bpm, o, ALTERNATIVE_SPACING)) {
            continue;
        }
        let ratio = if best_score > 1e-9 {
            (score / best_score).min(1.0)
        } else {
            0.0
        };
        out.push(((bpm * 10.0).round() / 10.0, confidence * ratio as f32));
        if out.len() == MAX_ALTERNATIVES {
            break;
        }
    }
    out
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

    /// Faixa com estrutura: nota de baixo no tempo 1 de cada compasso e um prato (crash) no
    /// início de cada frase de 4 compassos. `offset` é o primeiro tempo 1.
    fn phrased_track(bpm: f64, seconds: f64, offset: f64) -> Vec<f32> {
        let mut out = track(bpm, seconds, offset);
        let beat = 60.0 / bpm;
        let mut seed = 777u32;
        let mut bar = 0u32;
        loop {
            let t = offset + f64::from(bar) * 4.0 * beat;
            if t >= seconds {
                break;
            }
            let at = (t * f64::from(RATE)) as usize;
            for i in 0..(0.4 * f64::from(RATE)) as usize {
                if let Some(s) = out.get_mut(at + i) {
                    let tt = i as f32 / RATE as f32;
                    *s += (std::f32::consts::TAU * 73.0 * tt).sin() * (-tt * 6.0).exp() * 0.7;
                }
            }
            if bar.is_multiple_of(4) {
                for i in 0..(0.9 * f64::from(RATE)) as usize {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let n = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
                    if let Some(s) = out.get_mut(at + i) {
                        *s += n * (-(i as f32) / 9_000.0).exp() * 0.5;
                    }
                }
            }
            bar += 1;
        }
        out
    }

    /// Distância circular de `a` a `b` dentro de um período.
    fn circ(a: f64, b: f64, period: f64) -> f64 {
        let d = (a - b).rem_euclid(period);
        d.min(period - d)
    }

    #[test]
    fn first_beat_is_the_bar_downbeat_and_phrases_are_found() {
        let bpm = 124.0;
        let beat_ms = 60_000.0 / bpm;
        for offset in [0.2, 0.55, 1.1] {
            let r = bpm_of(&phrased_track(bpm, 70.0, offset), &BpmConfig::default());
            let bar = circ(r.first_beat_ms, offset * 1000.0, 4.0 * beat_ms);
            assert!(
                bar < 40.0,
                "offset {offset}: tempo 1 em {} ms",
                r.first_beat_ms
            );
            let phrase = r.phrase_start_ms.unwrap();
            let p = circ(phrase, offset * 1000.0, 16.0 * beat_ms);
            assert!(p < 40.0, "offset {offset}: frase em {phrase} ms");
        }
    }

    #[test]
    fn favorites_snap_close_results_and_boost_only_nearby_tempos() {
        // Perto de um favorito o bônus é máximo; longe, nenhum.
        let near = favorite_factor(130.0, &[130.0]);
        assert!((near - (1.0 + FAVORITE_BOOST)).abs() < 1e-9);
        assert!((favorite_factor(98.0, &[130.0]) - 1.0).abs() < 1e-6);
        assert!((favorite_factor(100.0, &[]) - 1.0).abs() < 1e-12);

        // O resultado de uma faixa de 130,1 BPM vira exatamente o favorito 130.
        let pcm = track(130.1, 40.0, 0.2);
        let r = analyze_with(&pcm, RATE, &BpmConfig::default(), &[], &[130.0]).unwrap();
        assert!((r.bpm - 130.0).abs() < f64::EPSILON, "{}", r.bpm);
        // Sem favoritos, fica o valor medido.
        let plain = analyze(&pcm, RATE, &BpmConfig::default()).unwrap();
        assert!((plain.bpm - 130.0).abs() < 1.0);

        // Favorito que não é o andamento da faixa vira alternativa, nunca o resultado.
        let other = analyze_with(&pcm, RATE, &BpmConfig::default(), &[], &[98.0]).unwrap();
        assert!((other.bpm - 130.0).abs() < 1.0, "{}", other.bpm);
        assert!(
            other
                .alternatives
                .iter()
                .any(|&(b, _)| (b - 98.0).abs() < 0.01)
        );
    }

    #[test]
    fn reanalysis_skips_the_rejected_tempo_and_lists_alternatives() {
        let pcm = track(130.0, 40.0, 0.2);
        let cfg = BpmConfig::default();
        let first = analyze(&pcm, RATE, &cfg).unwrap();
        assert!((first.bpm - 130.0).abs() < 1.0, "{}", first.bpm);
        assert!(!first.alternatives.is_empty(), "há outros picos na curva");
        let second = analyze_excluding(&pcm, RATE, &cfg, &[first.bpm]).unwrap();
        assert!(
            (second.bpm - first.bpm).abs() > first.bpm * EXCLUDE_TOLERANCE,
            "reanálise repetiu {} → {}",
            first.bpm,
            second.bpm
        );
        for (b, _) in &second.alternatives {
            assert!(
                (b - first.bpm).abs() > first.bpm * EXCLUDE_TOLERANCE,
                "alternativa {b}"
            );
        }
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

    /// Bumbo realista: varredura de 150 para 50 Hz com decaimento, `attack_ms` de subida e, se `click`,
    /// um estalo no começo (como o bumbo de uma música real).
    fn kicks(bpm: f64, seconds: f64, offset: f64, attack_ms: f64, click: bool) -> Vec<f32> {
        let n = (f64::from(RATE) * seconds) as usize;
        let mut out = vec![0f32; n];
        let beat = 60.0 / bpm;
        let mut k = 0u32;
        loop {
            let t = offset + f64::from(k) * beat;
            if t >= seconds - 0.2 {
                break;
            }
            let at = (t * f64::from(RATE)) as usize;
            let mut phase = 0.0f64;
            for i in 0..(0.25 * f64::from(RATE)) as usize {
                let tt = i as f64 / f64::from(RATE);
                phase +=
                    std::f64::consts::TAU * (50.0 + 100.0 * (-tt * 40.0).exp()) / f64::from(RATE);
                let rise = (tt * 1000.0 / attack_ms).min(1.0);
                let mut v = phase.sin() * (-tt * 12.0).exp() * rise * 0.8;
                if click && i < 60 {
                    v += 0.5 * (1.0 - i as f64 / 60.0) * if i % 2 == 0 { 1.0 } else { -1.0 };
                }
                if let Some(s) = out.get_mut(at + i) {
                    *s += v as f32;
                }
            }
            k += 1;
        }
        out
    }

    #[test]
    fn the_grid_lands_on_the_kick_onset_whatever_the_attack_shape() {
        let bpm = 126.0;
        let period_ms = 60_000.0 / bpm;
        // Bumbo seco, com estalo e de subida mais lenta (3 ms): a linha cai na borda do ataque.
        // Grave de subida muito lenta (25 ms) com estalo: vale o estalo, que é o que se ouve.
        for (attack_ms, click, tolerance) in [
            (0.5, true, 12.0),
            (0.5, false, 12.0),
            (3.0, false, 12.0),
            (25.0, true, 16.0),
        ] {
            for offset in [0.0, 0.1, 0.21, 0.33, 0.47] {
                let r = bpm_of(
                    &kicks(bpm, 40.0, offset, attack_ms, click),
                    &BpmConfig::default(),
                );
                let d = (r.first_beat_ms - offset * 1000.0).rem_euclid(period_ms);
                let d = if d > period_ms / 2.0 {
                    d - period_ms
                } else {
                    d
                };
                assert!(
                    d.abs() < tolerance,
                    "ataque {attack_ms} ms, estalo {click}, offset {offset}: erro {d:.1} ms"
                );
            }
        }
    }
}
