//! Energia 1–10 e drop (spec §13.3, módulo "Detecção de drop/energia"), a partir da curva de
//! loudness da faixa ([`crate::loudness`]). Não depende de modelo treinado: são três medidas que
//! o DJ reconhece, e por isso dá para explicar a nota.
//!
//! - **Volume**: o loudness de curto prazo nas partes mais altas (percentil 90).
//! - **Pegada**: quanto o volume oscila de 100 em 100 ms nessas partes (bumbo, ataques).
//! - **Fôlego**: que fração da faixa fica perto do volume máximo (faixa que "não desce").
//!
//! O **drop** é o ponto em que a faixa sai de um trecho mais baixo e chega ao volume máximo
//! com o maior salto; sem salto claro, é o primeiro momento no volume máximo. Serve de ponto de
//! prévia no Garimpo.

use crate::loudness::Loudness;

/// Versão do algoritmo. Mudou → o módulo pode reanalisar.
pub const ENERGY_VERSION: &str = "energy-1";

/// Janela (em segundos) comparada antes e depois de cada candidato a drop.
const DROP_WINDOW: usize = 8;
/// Salto mínimo (LU) para chamar de drop.
const DROP_MIN_JUMP: f64 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Energy {
    /// 1 (calma) a 10 (pico de pista).
    pub level: u8,
    /// Partes da nota, de 0 a 1: volume, pegada e fôlego.
    pub loudness: f64,
    pub punch: f64,
    pub sustain: f64,
    /// Ponto do drop (ms), se a faixa tem um.
    pub drop_ms: Option<i64>,
    /// O salto até o drop foi claro (≥ 2 LU)?
    pub clear_drop: bool,
}

fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let i = ((v.len() - 1) as f64 * p).round() as usize;
    v[i]
}

fn mean(v: &[f64]) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let n = v.len().max(1) as f64;
    v.iter().sum::<f64>() / n
}

/// Normaliza `x` de `[lo, hi]` para `[0, 1]`.
fn norm(x: f64, lo: f64, hi: f64) -> f64 {
    ((x - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// Energia e drop da faixa. `None` com menos de 20 s de áudio.
#[must_use]
pub fn analyze(l: &Loudness) -> Option<Energy> {
    let st = &l.short_term;
    if st.len() < 20 {
        return None;
    }
    let top = percentile(st, 0.9);
    // Segundos "no alto": até 4 LU abaixo do percentil 90.
    let high: Vec<usize> = (0..st.len()).filter(|&i| st[i] >= top - 4.0).collect();
    #[allow(clippy::cast_precision_loss)]
    let sustain = high.len() as f64 / st.len() as f64;
    // Oscilação média entre trechos de 100 ms dentro dos segundos no alto.
    let diffs: Vec<f64> = high
        .iter()
        .flat_map(|&s| {
            let a = s * 10;
            let b = (a + 10).min(l.momentary.len());
            l.momentary[a.min(b)..b]
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .collect::<Vec<_>>()
        })
        .collect();
    let punch_db = mean(&diffs);

    let loudness = norm(top, -18.0, -6.0);
    let punch = norm(punch_db, 0.5, 5.0);
    let sustain_n = norm(sustain, 0.2, 0.8);
    let score = 0.5 * loudness + 0.25 * punch + 0.25 * sustain_n;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let level = (1.0 + (9.0 * score).round()).clamp(1.0, 10.0) as u8;

    let (drop_ms, clear_drop) = find_drop(l, top);
    Some(Energy {
        level,
        loudness,
        punch,
        sustain: sustain_n,
        drop_ms,
        clear_drop,
    })
}

/// Maior salto de um trecho mais baixo para o volume máximo; refinado para o trecho de 100 ms.
fn find_drop(l: &Loudness, top: f64) -> (Option<i64>, bool) {
    let st = &l.short_term;
    let w = DROP_WINDOW;
    let mut best: Option<(usize, f64)> = None;
    if st.len() > 2 * w {
        for t in w..st.len() - w {
            let after = mean(&st[t..t + w]);
            if after < top - 3.0 {
                continue;
            }
            let jump = after - mean(&st[t - w..t]);
            if best.is_none_or(|(_, j)| jump > j) {
                best = Some((t, jump));
            }
        }
    }
    let (second, clear) = match best {
        Some((t, jump)) if jump >= DROP_MIN_JUMP => (t, true),
        _ => match st.iter().position(|&v| v >= top - 1.0) {
            Some(t) => (t, false),
            None => return (None, false),
        },
    };
    // A janela de 3 s do segundo `t` cobre t..t+3: o salto real está por ali. Procura, entre
    // t−2 s e t+3 s, o trecho de 100 ms com a maior subida em relação ao segundo anterior.
    let m = &l.momentary;
    let from = second.saturating_sub(2) * 10;
    let to = ((second + 3) * 10).min(m.len());
    let at = (from.max(10)..to)
        .max_by(|&a, &b| {
            let ja = m[a] - mean(&m[a - 10..a]);
            let jb = m[b] - mean(&m[b - 10..b]);
            ja.total_cmp(&jb)
        })
        .unwrap_or(second * 10);
    let ms = i64::try_from(at * 100).unwrap_or(i64::MAX);
    (Some(ms), clear)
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
    use crate::loudness::measure;

    const RATE: u32 = 22_050;

    /// Bumbo sintético (60 Hz com corpo em 180 Hz) a cada `beat` s, sobre um chiado agudo.
    fn kicks(seconds: f32, beat: f32, db: f32) -> Vec<f32> {
        let amp = 10f32.powf(db / 20.0);
        let n = (RATE as f32 * seconds) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let p = t % beat;
                amp * (2.0 * std::f32::consts::PI * 60.0 * p).sin() * (-p * 12.0).exp()
                    + amp * 0.6 * (2.0 * std::f32::consts::PI * 180.0 * p).sin() * (-p * 6.0).exp()
                    + amp * 0.25 * (2.0 * std::f32::consts::PI * 3000.0 * t).sin()
            })
            .collect()
    }

    fn pad(seconds: f32, db: f32) -> Vec<f32> {
        let amp = 10f32.powf(db / 20.0);
        (0..(RATE as f32 * seconds) as usize)
            .map(|i| amp * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / RATE as f32).sin())
            .collect()
    }

    #[test]
    fn finds_the_drop_after_a_quiet_breakdown() {
        let mut a = pad(30.0, -30.0);
        a.extend(kicks(60.0, 0.48, -4.0));
        let e = analyze(&measure(&a, RATE, 1).unwrap()).unwrap();
        assert!(e.clear_drop, "{e:?}");
        let d = e.drop_ms.unwrap();
        assert!((d - 30_000).abs() <= 500, "{d}");
    }

    #[test]
    fn loud_punchy_track_scores_higher_than_a_soft_pad() {
        let hard = analyze(&measure(&kicks(90.0, 0.45, -3.0), RATE, 1).unwrap()).unwrap();
        let soft = analyze(&measure(&pad(90.0, -28.0), RATE, 1).unwrap()).unwrap();
        assert!(hard.level >= 6, "{hard:?}");
        assert!(soft.level <= 4, "{soft:?}");
        assert!(!soft.clear_drop);
    }

    #[test]
    fn too_short() {
        assert!(analyze(&measure(&pad(10.0, -10.0), RATE, 1).unwrap()).is_none());
    }
}
