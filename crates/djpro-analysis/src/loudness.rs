//! Loudness EBU R128 / ITU-R BS.1770-4 (spec §13.3, módulo "Loudness"), mais a energia de curto
//! prazo usada pelo módulo de energia/drop.
//!
//! O medidor é de fluxo: recebe blocos intercalados (L R L R…) na taxa original e guarda só a
//! energia de cada trecho de 100 ms. Por isso a faixa inteira não precisa ficar na memória.
//!
//! 1. Filtro K (prateleira de agudos + passa-altas), com coeficientes calculados para a taxa do
//!    arquivo (mesma fórmula do `libebur128`).
//! 2. Média quadrática por canal em trechos de 100 ms; blocos de 400 ms (4 trechos, 75% de
//!    sobreposição).
//! 3. Integrado: blocos acima de −70 LUFS (porta absoluta), depois acima da média − 10 LU
//!    (porta relativa).

/// Versão do algoritmo. Mudou → o módulo pode reanalisar.
pub const LOUDNESS_VERSION: &str = "loudness-1";

/// Loudness mais baixo que se registra (silêncio vira isso).
pub const FLOOR_LUFS: f64 = -70.0;

#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn run(&mut self, x: f64) -> f64 {
        // Forma direta transposta II.
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Os dois estágios do filtro K para a taxa `rate`.
fn k_filter(rate: f64) -> [Biquad; 2] {
    // Estágio 1: prateleira de agudos (+4 dB acima de ~1,5 kHz), efeito da cabeça.
    let (f0, g, q) = (
        1_681.974_450_955_533,
        3.999_843_853_973_347,
        0.707_175_236_955_419_6,
    );
    let k = (std::f64::consts::PI * f0 / rate).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        z: [0.0; 2],
    };
    // Estágio 2: passa-altas em ~38 Hz (curva RLB).
    let (f0, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
    let k = (std::f64::consts::PI * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let high_pass = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        z: [0.0; 2],
    };
    [shelf, high_pass]
}

/// Converte a soma das médias quadráticas (já com o peso dos canais) em LUFS.
fn lufs(power: f64) -> f64 {
    if power <= 0.0 {
        FLOOR_LUFS
    } else {
        (-0.691 + 10.0 * power.log10()).max(FLOOR_LUFS)
    }
}

/// Medidor de loudness em fluxo.
#[derive(Debug, Clone)]
pub struct LoudnessMeter {
    channels: usize,
    filters: Vec<[Biquad; 2]>,
    /// Amostras por trecho de 100 ms.
    segment_len: usize,
    /// Soma dos quadrados filtrados no trecho atual, por canal.
    acc: Vec<f64>,
    filled: usize,
    /// Potência (soma das médias quadráticas dos canais) de cada trecho de 100 ms.
    segments: Vec<f64>,
    peak: f32,
}

/// Resultado da medição.
#[derive(Debug, Clone, PartialEq)]
pub struct Loudness {
    /// Loudness integrado (LUFS).
    pub integrated: f64,
    /// Pico de amostra (dBFS). Não é o pico real (sem sobreamostragem).
    pub peak_db: f64,
    /// Loudness de curto prazo (janela de 3 s) a cada segundo, em LUFS.
    pub short_term: Vec<f64>,
    /// Loudness de cada trecho de 100 ms (LUFS), para achar ataques e o drop.
    pub momentary: Vec<f64>,
}

impl LoudnessMeter {
    #[must_use]
    pub fn new(rate: u32, channels: usize) -> Self {
        let channels = channels.max(1);
        Self {
            channels,
            filters: vec![k_filter(f64::from(rate.max(1))); channels],
            segment_len: (rate as usize / 10).max(1),
            acc: vec![0.0; channels],
            filled: 0,
            segments: Vec::new(),
            peak: 0.0,
        }
    }

    /// Acrescenta amostras intercaladas.
    pub fn push(&mut self, interleaved: &[f32]) {
        for frame in interleaved.chunks_exact(self.channels) {
            for ((x, [shelf, high_pass]), acc) in
                frame.iter().zip(&mut self.filters).zip(&mut self.acc)
            {
                self.peak = self.peak.max(x.abs());
                let y = high_pass.run(shelf.run(f64::from(*x)));
                *acc += y * y;
            }
            self.filled += 1;
            if self.filled == self.segment_len {
                #[allow(clippy::cast_precision_loss)]
                let n = self.segment_len as f64;
                // Canais L, R (e C) pesam 1; os surround (1,41) não entram em música estéreo.
                self.segments.push(self.acc.iter().map(|a| a / n).sum());
                self.acc.iter_mut().for_each(|a| *a = 0.0);
                self.filled = 0;
            }
        }
    }

    /// Fecha a medição. `None` sem ao menos 400 ms de áudio.
    #[must_use]
    pub fn finish(self) -> Option<Loudness> {
        if self.segments.len() < 4 {
            return None;
        }
        // Blocos de 400 ms com passo de 100 ms.
        let blocks: Vec<f64> = self
            .segments
            .windows(4)
            .map(|w| w.iter().sum::<f64>() / 4.0)
            .collect();
        let abs_gate: Vec<f64> = blocks
            .iter()
            .copied()
            .filter(|&p| lufs(p) > FLOOR_LUFS)
            .collect();
        let integrated = if abs_gate.is_empty() {
            FLOOR_LUFS
        } else {
            #[allow(clippy::cast_precision_loss)]
            let mean = abs_gate.iter().sum::<f64>() / abs_gate.len() as f64;
            let relative = lufs(mean) - 10.0;
            let gated: Vec<f64> = abs_gate
                .into_iter()
                .filter(|&p| lufs(p) > relative)
                .collect();
            #[allow(clippy::cast_precision_loss)]
            let m = gated.iter().sum::<f64>() / gated.len().max(1) as f64;
            lufs(m)
        };
        // Curto prazo: 3 s (30 trechos) a cada 1 s (10 trechos).
        let short_term = (0..self.segments.len())
            .step_by(10)
            .map(|start| {
                let end = (start + 30).min(self.segments.len());
                #[allow(clippy::cast_precision_loss)]
                let p = self.segments[start..end].iter().sum::<f64>() / (end - start) as f64;
                lufs(p)
            })
            .collect();
        let momentary = self.segments.iter().map(|&p| lufs(p)).collect();
        let peak_db = if self.peak > 0.0 {
            20.0 * f64::from(self.peak).log10()
        } else {
            -f64::INFINITY
        };
        Some(Loudness {
            integrated,
            peak_db,
            short_term,
            momentary,
        })
    }
}

/// Mede de uma vez um áudio já decodificado (intercalado).
#[must_use]
pub fn measure(interleaved: &[f32], rate: u32, channels: usize) -> Option<Loudness> {
    let mut m = LoudnessMeter::new(rate, channels);
    m.push(interleaved);
    m.finish()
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

    fn sine(rate: u32, hz: f32, db: f32, seconds: f32, channels: usize) -> Vec<f32> {
        let amp = 10f32.powf(db / 20.0);
        let n = (rate as f32 * seconds) as usize;
        (0..n)
            .flat_map(|i| {
                let s = amp * (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin();
                std::iter::repeat_n(s, channels)
            })
            .collect()
    }

    #[test]
    fn ebu_tech_3341_stereo_sine_is_minus_23() {
        // EBU Tech 3341, caso 1: seno de 1 kHz a −23 dBFS nos dois canais → −23,0 LUFS.
        for rate in [44_100, 48_000] {
            let l = measure(&sine(rate, 1000.0, -23.0, 20.0, 2), rate, 2).unwrap();
            assert!(
                (l.integrated + 23.0).abs() < 0.1,
                "{rate}: {}",
                l.integrated
            );
            assert!((l.peak_db + 23.0).abs() < 0.1, "{}", l.peak_db);
        }
    }

    #[test]
    fn relative_gate_ignores_quiet_parts() {
        // EBU Tech 3341, caso 3: −36, −23, −36 dBFS (10 s, 60 s, 10 s) → −23 LUFS.
        let rate = 48_000;
        let mut a = sine(rate, 1000.0, -36.0, 10.0, 2);
        a.extend(sine(rate, 1000.0, -23.0, 60.0, 2));
        a.extend(sine(rate, 1000.0, -36.0, 10.0, 2));
        let l = measure(&a, rate, 2).unwrap();
        assert!((l.integrated + 23.0).abs() < 0.1, "{}", l.integrated);
        assert_eq!(l.short_term.len(), 80);
    }

    #[test]
    fn silence_and_short_audio() {
        let l = measure(&vec![0.0; 48_000 * 2], 48_000, 2).unwrap();
        assert!((l.integrated - FLOOR_LUFS).abs() < f64::EPSILON);
        assert!(measure(&[0.1; 100], 48_000, 2).is_none());
    }

    #[test]
    fn streaming_matches_one_shot() {
        let rate = 44_100;
        let a = sine(rate, 440.0, -12.0, 5.0, 2);
        let mut m = LoudnessMeter::new(rate, 2);
        for chunk in a.chunks(1234 * 2) {
            m.push(chunk);
        }
        let s = m.finish().unwrap();
        let o = measure(&a, rate, 2).unwrap();
        assert!((s.integrated - o.integrated).abs() < 1e-9);
    }
}
