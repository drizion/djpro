//! Ondas das faixas (`PWAV`, `PWV2`, `PWV3`, `PWV4`, `PWV5`, `PWV6`, `PWV7`, `PWVC`).
//!
//! O aparelho só **desenha** o que está no arquivo; ele não recalcula nada. As ondas de detalhe e as
//! prévias coloridas seguem o cálculo que o Rekordbox faz (`WaveCreator`), conforme descrito e
//! reproduzido pelo projeto `rbxport` (GPL-2.0-or-later, compatível com a licença do DJPro): um
//! pico por milissegundo para cada banda de frequência, depois pontos e colunas postos sobre esses
//! milissegundos. Conferido contra o Rekordbox em faixas reais; veja `docs/FORMATO_PENDRIVE.md`
//! para a taxa de acerto de cada seção.
//!
//! Uso: alimente [`WaveformBuilder`] com o áudio (`f32` entre −1 e 1) e chame `finish`.

// Conversões de nível de áudio para bytes: os valores são limitados antes de cada conversão.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::manual_midpoint // expressões do Rekordbox como escritas, para o arredondamento bater
)]

use std::f64::consts::{FRAC_1_SQRT_2, PI, SQRT_2};

use crate::anlz::Section;

mod blue_overview;

/// Entradas por segundo das ondas de detalhe (`PWV3`, `PWV5`, `PWV7`).
pub const DETAIL_PER_SEC: u32 = 150;
/// Colunas da prévia azul (`PWAV`).
pub const PWAV_COLUMNS: usize = 400;
/// Colunas da prévia pequena (`PWV2`).
pub const PWV2_COLUMNS: usize = 100;
/// Colunas das prévias coloridas (`PWV4`, `PWV6`).
pub const OVERVIEW_COLUMNS: usize = 1200;

/// Maior corte de filtro como fração da taxa (Nyquist é 0,5); só age abaixo de 20 kHz.
const MAX_CUTOFF_OF_RATE: f64 = 0.45;
/// Taxas abaixo disto não rendem blocos de 1/150 s com amostras.
const MIN_RATE: u32 = 8000;
/// Ganho mínimo e máximos das três bandas (`PWVC`).
const GAIN_FLOOR: f64 = 0.8;
const GAIN_CAP: [f64; 3] = [3.0, 3.0, 5.0];
/// Quanto o envelope do `PWV7` volta no tempo e quanto cai a cada milissegundo.
const ENVELOPE_BACK_MS: [usize; 3] = [300, 200, 100];
const ENVELOPE_DECAY: [f32; 3] = [0.99, 0.98, 0.97];
/// Parcela do pico abaixo de 150 Hz que torna o bloco do `PWV3` mais ou menos branco.
const WHITENESS: [f64; 7] = [0.875, 0.75, 0.625, 0.5, 0.375, 0.25, 0.125];

/// Erros ao montar as ondas.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WaveformError {
    #[error("taxa de amostragem {0} Hz fora do suportado")]
    BadRate(u32),
    #[error("áudio sem amostras")]
    Empty,
}

/// Filtro biquad (receita RBJ, Q = 1/√2) em forma direta I.
#[derive(Debug, Clone)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    fn new(hz: f64, rate: f64, numerator: impl Fn(f64) -> [f64; 3]) -> Self {
        // Corte sempre abaixo de Nyquist: em 8 a 16 kHz o 9 kHz do agudo deixaria o filtro instável.
        let hz = hz.min(rate * MAX_CUTOFF_OF_RATE);
        let w0 = 2.0 * PI * hz / rate;
        let alpha = w0.sin() / (2.0 * FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        Self {
            b: numerator(w0.cos()).map(|b| b / a0),
            a: [-2.0 * w0.cos() / a0, (1.0 - alpha) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn low_pass(hz: f64, rate: f64) -> Self {
        Self::new(hz, rate, |c| [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0])
    }

    fn high_pass(hz: f64, rate: f64) -> Self {
        Self::new(hz, rate, |c| [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0])
    }

    /// Passa-baixa Butterworth bilinear de 2ª ordem, o que o Rekordbox usa no `PWV3`.
    fn butterworth_low_pass(hz: f64, rate: f64) -> Self {
        let hz = hz.min(rate * MAX_CUTOFF_OF_RATE);
        let k = (PI * hz / rate).tan();
        let norm = 1.0 / (1.0 + SQRT_2 * k + k * k);
        Self {
            b: [k * k * norm, 2.0 * k * k * norm, k * k * norm],
            a: [
                2.0 * (k * k - 1.0) * norm,
                (1.0 - SQRT_2 * k + k * k) * norm,
            ],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Biquads um depois do outro.
#[derive(Debug, Clone)]
struct Chain(Vec<Biquad>);

impl Chain {
    fn run(&mut self, x: f64) -> f64 {
        self.0.iter_mut().fold(x, |v, stage| stage.run(v))
    }

    /// Módulo da amostra filtrada, como o Rekordbox a guarda.
    fn peak(&mut self, x: f64) -> f64 {
        scaled(self.run(x).abs())
    }
}

/// Amostra como o Rekordbox a guarda: × 32768, truncada, dentro de 16 bits.
fn scaled(x: f64) -> f64 {
    (x * 32768.0).trunc().clamp(-32768.0, 32767.0)
}

/// Todos os filtros pelos quais passam os valores de cada milissegundo.
#[derive(Debug, Clone)]
struct Filters {
    /// Três bandas: grave ≤ 300 Hz, médio 250–1200 Hz, agudo 3–9 kHz.
    three: [Chain; 3],
    /// Grave abaixo de 400 Hz (terceiro byte do `PWV4`).
    bass: Chain,
    /// Bandas do detalhe colorido: ≤ 100 Hz, 300–3000 Hz, ≥ 1500 Hz.
    detail: [Chain; 3],
    /// Bandas da prévia colorida: ≤ 200 Hz, 200–2000 Hz, ≥ 2000 Hz (dois filtros cada).
    colour: [Chain; 3],
}

impl Filters {
    fn new(rate: f64) -> Self {
        let chain = |stages: &[(bool, f64)]| {
            Chain(
                stages
                    .iter()
                    .map(|&(low, hz)| {
                        if low {
                            Biquad::low_pass(hz, rate)
                        } else {
                            Biquad::high_pass(hz, rate)
                        }
                    })
                    .collect(),
            )
        };
        Self {
            three: [
                chain(&[(true, 300.0)]),
                chain(&[(false, 250.0), (true, 1200.0)]),
                chain(&[(false, 3000.0), (true, 9000.0)]),
            ],
            bass: chain(&[(true, 400.0)]),
            detail: [
                chain(&[(true, 100.0)]),
                chain(&[(false, 300.0), (true, 3000.0)]),
                chain(&[(false, 1500.0)]),
            ],
            colour: [
                chain(&[(true, 200.0), (true, 200.0)]),
                chain(&[
                    (false, 200.0),
                    (false, 200.0),
                    (true, 2000.0),
                    (true, 2000.0),
                ]),
                chain(&[(false, 2000.0), (false, 2000.0)]),
            ],
        }
    }
}

/// Valores de cada milissegundo, todos inteiros de 16 bits.
#[derive(Debug, Default, Clone)]
struct PerMs {
    /// Picos das três bandas.
    three: [Vec<i16>; 3],
    /// Maior e menor amostra com sinal e pico do grave (< 400 Hz).
    top: Vec<i16>,
    bottom: Vec<i16>,
    bass: Vec<i16>,
    /// Picos das bandas da prévia colorida, ponderados pela parcela de amostras em que a banda liderou.
    colour: [Vec<i16>; 3],
    /// Picos das bandas do detalhe colorido.
    detail: [Vec<i16>; 3],
}

impl PerMs {
    fn len(&self) -> usize {
        self.top.len()
    }

    fn all(&mut self) -> [&mut Vec<i16>; 12] {
        let [t0, t1, t2] = &mut self.three;
        let [c0, c1, c2] = &mut self.colour;
        let [d0, d1, d2] = &mut self.detail;
        [
            t0,
            t1,
            t2,
            &mut self.top,
            &mut self.bottom,
            &mut self.bass,
            c0,
            c1,
            c2,
            d0,
            d1,
            d2,
        ]
    }

    /// Um milissegundo novo, tudo em repouso.
    fn open(&mut self) {
        for values in self.all() {
            values.push(0);
        }
    }

    /// Exatamente os milissegundos da faixa: o último quadro pode não abrir o último.
    fn resize(&mut self, ms: usize) {
        for values in self.all() {
            values.resize(ms, 0);
        }
    }

    fn take(&mut self, at: usize, x: f64, filters: &mut Filters, colour_ms: &mut ColourMs) {
        for (values, filter) in self.three.iter_mut().zip(&mut filters.three) {
            raise(&mut values[at], filter.peak(x));
        }
        let sample = scaled(x);
        raise(&mut self.top[at], sample);
        if sample < f64::from(self.bottom[at]) {
            self.bottom[at] = sample as i16;
        }
        raise(&mut self.bass[at], filters.bass.peak(x));
        for (values, filter) in self.detail.iter_mut().zip(&mut filters.detail) {
            raise(&mut values[at], filter.peak(x));
        }
        colour_ms.add([
            filters.colour[0].run(x),
            filters.colour[1].run(x),
            filters.colour[2].run(x),
        ]);
    }
}

fn raise(held: &mut i16, value: f64) {
    if value > f64::from(*held) {
        *held = value as i16;
    }
}

/// Um milissegundo das bandas coloridas enquanto ele se enche.
#[derive(Debug, Default, Clone)]
struct ColourMs {
    peak: [f64; 3],
    led: [usize; 3],
    samples: usize,
}

impl ColourMs {
    fn add(&mut self, bands: [f64; 3]) {
        let leader = (0..3).fold(
            0,
            |led, band| if bands[band] > bands[led] { band } else { led },
        );
        self.led[leader] += 1;
        for (peak, value) in self.peak.iter_mut().zip(bands) {
            *peak = peak.max(scaled(value.abs()));
        }
        self.samples += 1;
    }

    fn close(&mut self, colour: &mut [Vec<i16>; 3], at: usize) {
        if self.samples > 0 {
            for (band, values) in colour.iter_mut().enumerate() {
                // Banda em escala cheia vale inteira, por pouco que tenha liderado.
                values[at] = if self.peak[band] >= 32767.0 {
                    32767
                } else {
                    (self.peak[band] * self.led[band] as f64 / self.samples as f64).trunc() as i16
                };
            }
        }
        *self = Self::default();
    }
}

/// Blocos de `taxa/150` quadros da mistura inteira em mono (`PWV3`): pico do bloco e pico abaixo
/// de 150 Hz.
#[derive(Debug, Clone)]
struct BlueBlocks {
    rate: f64,
    /// Quadros vistos e quadro que fecha o bloco aberto (`ceil((n+1)·taxa/150)`): em taxas que não
    /// dividem por 150 (32 kHz, 8 kHz…) os blocos alternam de tamanho e a conta fecha com o `PWV5`.
    seen: usize,
    edge: usize,
    below_150: Biquad,
    open: (f64, f64),
    fill: usize,
    blocks: Vec<(f64, f64)>,
}

impl BlueBlocks {
    fn new(rate: f64) -> Self {
        Self {
            rate,
            seen: 0,
            edge: ((rate / f64::from(DETAIL_PER_SEC)).ceil() as usize).max(1),
            below_150: Biquad::butterworth_low_pass(150.0, rate),
            open: (0.0, 0.0),
            fill: 0,
            blocks: Vec::new(),
        }
    }

    fn push(&mut self, frame: [i16; 2]) {
        let x = f64::from((i32::from(frame[0]) + i32::from(frame[1])) / 2);
        let filtered = self.below_150.run(x).trunc().abs().min(32767.0);
        self.open = (
            self.open.0.max(x.abs().min(32767.0)),
            self.open.1.max(filtered),
        );
        self.fill += 1;
        self.seen += 1;
        if self.seen == self.edge {
            self.blocks.push(self.open);
            self.open = (0.0, 0.0);
            self.fill = 0;
            let closed = self.blocks.len() + 1;
            self.edge = ((closed as f64 * self.rate / f64::from(DETAIL_PER_SEC)).ceil() as usize)
                .max(self.seen + 1);
        }
    }

    /// Um byte por bloco: três bits de brancura sobre cinco de altura contra o bloco mais alto.
    fn finish(mut self) -> Vec<u8> {
        if self.fill > 0 {
            self.blocks.push(self.open);
        }
        let loudest = self
            .blocks
            .iter()
            .map(|block| block.0)
            .fold(0.0, f64::max)
            .max(1.0);
        self.blocks
            .iter()
            .map(|&(peak, low)| {
                let white = if peak == 0.0 {
                    7
                } else {
                    WHITENESS
                        .iter()
                        .position(|&share| low / peak >= share)
                        .unwrap_or(7) as u8
                };
                (white << 5) | height_of(peak, loudest).min(31)
            })
            .collect()
    }
}

/// Monta as ondas de uma faixa a partir do áudio.
#[derive(Debug)]
pub struct WaveformBuilder {
    rate: f64,
    filters: Filters,
    per_ms: PerMs,
    /// Quadros recebidos, milissegundo em preenchimento e o quadro que o fecha: o milissegundo `i`
    /// tem os quadros de `ceil(i·taxa/1000)` até `ceil((i+1)·taxa/1000)`.
    frames: usize,
    at: usize,
    next: usize,
    colour_ms: ColourMs,
    blue: BlueBlocks,
    overview_blue: blue_overview::BlueOverview,
}

impl WaveformBuilder {
    pub fn new(sample_rate: u32) -> Result<Self, WaveformError> {
        if sample_rate < MIN_RATE {
            return Err(WaveformError::BadRate(sample_rate));
        }
        let rate = f64::from(sample_rate);
        Ok(Self {
            rate,
            filters: Filters::new(rate),
            per_ms: PerMs::default(),
            frames: 0,
            at: 0,
            next: (rate / 1000.0).ceil() as usize,
            colour_ms: ColourMs::default(),
            blue: BlueBlocks::new(rate),
            overview_blue: blue_overview::BlueOverview::new(sample_rate),
        })
    }

    /// Acrescenta áudio mono (−1 a 1).
    pub fn push(&mut self, samples: &[f32]) {
        for &s in samples {
            let q = quantize(s);
            self.push_frame([q, q]);
        }
    }

    /// Acrescenta áudio intercalado. Com mais de dois canais só os dois primeiros contam.
    pub fn push_interleaved(&mut self, samples: &[f32], channels: usize) {
        let channels = channels.max(1);
        for frame in samples.chunks_exact(channels) {
            let left = quantize(frame[0]);
            let right = if channels > 1 {
                quantize(frame[1])
            } else {
                left
            };
            self.push_frame([left, right]);
        }
    }

    fn push_frame(&mut self, frame: [i16; 2]) {
        if self.per_ms.len() == 0 {
            self.per_ms.open();
        }
        while self.frames >= self.next {
            self.colour_ms.close(&mut self.per_ms.colour, self.at);
            self.at += 1;
            self.next = (((self.at + 1) as f64) * self.rate / 1000.0).ceil() as usize;
            self.per_ms.open();
        }
        self.per_ms.take(
            self.at,
            to_mono(frame),
            &mut self.filters,
            &mut self.colour_ms,
        );
        self.blue.push(frame);
        self.overview_blue.push(frame);
        self.frames += 1;
    }

    /// Fecha o cálculo.
    pub fn finish(mut self) -> Result<Waveforms, WaveformError> {
        if self.frames == 0 {
            return Err(WaveformError::Empty);
        }
        self.colour_ms.close(&mut self.per_ms.colour, self.at);
        let ms = ((self.frames as f64) * 1000.0 / self.rate).ceil() as usize;
        self.per_ms.resize(ms);
        let columns = grid(ms, OVERVIEW_COLUMNS);
        let gains = Gains::of(&self.per_ms, &columns);
        let detail_points =
            ((self.frames as f64) * f64::from(DETAIL_PER_SEC) / self.rate).ceil() as usize;
        let points = grid(ms, detail_points);
        let pwvc = gains.coefficients();
        let (blue_preview, tiny_preview) = self.overview_blue.finish();
        Ok(Waveforms {
            pwav: blue_preview,
            pwv2: tiny_preview,
            pwvc,
            pwv6: overview(&gains),
            pwv7: detail(&self.per_ms, &points, pwvc),
            pwv4: colour_preview(&self.per_ms, &columns),
            pwv5: colour_detail(&self.per_ms, &points),
            pwv3: self.blue.finish(),
        })
    }
}

/// Amostra de −1 a 1 como inteiro de 16 bits (inverso da divisão por 32768 dos decodificadores).
fn quantize(x: f32) -> i16 {
    (f64::from(x) * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}

/// Canais parecidos em nível ficam com o mais alto (o direito num empate exato); senão, a média.
fn to_mono(frame: [i16; 2]) -> f64 {
    let left = f64::from(frame[0]) / 32767.0;
    let right = f64::from(frame[1]) / 32767.0;
    if (left.abs() - right.abs()).abs() >= 0.001 {
        f64::midpoint(left, right)
    } else if left.abs() > right.abs() {
        left
    } else {
        right
    }
}

/// Pontos sobre a grade de milissegundos: um acumulador ganha `points` por milissegundo e fecha um
/// ponto cada vez que chega a `ms`; vários fechando no mesmo milissegundo repetem seu intervalo.
fn grid(ms: usize, points: usize) -> Vec<(usize, usize)> {
    let (mut sum, mut first, mut out) = (0usize, 0usize, Vec::with_capacity(points));
    for at in 0..ms {
        sum += points;
        let closing = sum / ms.max(1);
        for _ in 0..closing {
            out.push((first, at));
        }
        sum -= closing * ms.max(1);
        if closing > 0 {
            first = at + 1;
        }
    }
    out.truncate(points);
    out
}

/// O ganho por banda que iguala as somas das bandas na prévia, escalado para a coluna mais alta
/// encher a altura e limitado pelo que o pico de cada banda permite e por [0,8, teto].
struct Gains {
    means: Vec<[f64; 3]>,
    raw: [f64; 3],
    held: [f64; 3],
}

impl Gains {
    fn of(per_ms: &PerMs, columns: &[(usize, usize)]) -> Self {
        let ms = per_ms.len();
        let lead = [ms / 1000, (2 * (ms / 1000)) / 3, ms / 3000];
        let means: Vec<[f64; 3]> = columns
            .iter()
            .map(|&(first, last)| {
                [0, 1, 2].map(|band| trailing_mean(&per_ms.three[band], first, last, lead[band]))
            })
            .collect();
        let sums = [0, 1, 2].map(|band| means.iter().map(|column| column[band]).sum::<f64>());
        let largest = sums.iter().copied().fold(0.0, f64::max);
        let equal = [0, 1, 2].map(|band| {
            if sums[band] == 0.0 {
                1.0
            } else {
                largest / sums[band]
            }
        });
        let tallest = means
            .iter()
            .map(|column| (0..3).map(|band| equal[band] * column[band]).sum::<f64>())
            .fold(0.0, f64::max)
            .max(f64::MIN_POSITIVE);
        let raw = [0, 1, 2].map(|band| 32768.0 * equal[band] / tallest);
        let peak =
            [0, 1, 2].map(|band| f64::from(per_ms.three[band].iter().copied().max().unwrap_or(0)));
        let treble = |x: f64| 16384.0 * (1.0 - (PI * x / 32768.0).cos());
        let held = [
            raw[0].min(32768.0 / peak[0].max(1.0)),
            raw[1].min(32768.0 / peak[1].max(1.0)),
            raw[2].min(32768.0 / treble(peak[2]).max(1.0)),
        ];
        Self { means, raw, held }
    }

    /// `PWVC`: o ganho de cada banda em porcentagem, 80 abaixo do piso.
    fn coefficients(&self) -> [u16; 3] {
        [0, 1, 2].map(|band| {
            if self.held[band] < GAIN_FLOOR {
                80
            } else {
                (100.0 * self.held[band].min(GAIN_CAP[band])).trunc() as u16
            }
        })
    }
}

/// Média de `values` em [primeiro − avanço, último]; o que vem antes do início conta como silêncio.
fn trailing_mean(values: &[i16], first: usize, last: usize, lead: usize) -> f64 {
    let from = first as i64 - lead as i64;
    let sum: f64 = (from.max(0) as usize..=last)
        .map(|at| f64::from(values[at]))
        .sum();
    sum / (last as i64 - from + 1) as f64
}

/// `PWV6`: médias das bandas por coluna no ganho sem teto, limitado a [0,8, teto].
fn overview(gains: &Gains) -> Vec<u8> {
    let scale = [0, 1, 2].map(|band| gains.raw[band].clamp(GAIN_FLOOR, GAIN_CAP[band]) / 256.0);
    gains
        .means
        .iter()
        .flat_map(|column| {
            (0..3).map(move |band| (column[band] * scale[band]).trunc() as i64 as u8)
        })
        .collect()
}

/// `PWV7`: por banda, um envelope que recomeça a um espaço fixo atrás de cada ponto, sobe na hora e
/// cai pelo seu decaimento, desenhado no ganho do `PWVC`.
fn detail(per_ms: &PerMs, points: &[(usize, usize)], coefficients: [u16; 3]) -> Vec<u8> {
    let gain = coefficients.map(|c| f32::from(c) * 0.01);
    points
        .iter()
        .flat_map(|&(_, at)| {
            let level = [0, 1, 2].map(|band| envelope(&per_ms.three[band], at, band));
            [
                (level[0] * gain[0] / 256.0).trunc() as i64 as u8,
                (level[1] * gain[1] / 256.0).trunc() as i64 as u8,
                (gain[2] * 64.0 * (1.0 - (level[2] * std::f32::consts::PI / 32768.0).cos())).trunc()
                    as i64 as u8,
            ]
        })
        .collect()
}

fn envelope(values: &[i16], at: usize, band: usize) -> f32 {
    let from = at.saturating_sub(ENVELOPE_BACK_MS[band]);
    (from + 1..=at).fold(f32::from(values[from]), |held, ms| {
        let value = f32::from(values[ms]);
        if value > held {
            value
        } else {
            value + (held - value) * ENVELOPE_DECAY[band]
        }
    })
}

/// `PWV4`: seis bytes com sinal por coluna: topo e fundo da onda, pico do grave e as três bandas
/// coloridas em janelas de ±12, ±1 e 0 ms.
fn colour_preview(per_ms: &PerMs, columns: &[(usize, usize)]) -> Vec<u8> {
    let byte = |value: i16| (f64::from(value) / 256.0).trunc() as i64 as i8 as u8;
    let most = |values: &[i16]| values.iter().copied().fold(0, i16::max);
    let least = |values: &[i16]| values.iter().copied().fold(0, i16::min);
    columns
        .iter()
        .flat_map(|&(first, last)| {
            [
                byte(most(window(&per_ms.top, first, last, 0))),
                byte(least(window(&per_ms.bottom, first, last, 0))),
                byte(most(window(&per_ms.bass, first, last, 0))),
                byte(most(window(&per_ms.colour[0], first, last, 12))),
                byte(most(window(&per_ms.colour[1], first, last, 1))),
                byte(most(window(&per_ms.colour[2], first, last, 0))),
            ]
        })
        .collect()
}

/// `PWV5`: uma palavra de 16 bits por ponto: três cores de 3 bits e altura de 5. As cores vêm dos
/// picos das bandas em janelas de ±12, ±1 e 0 ms; a altura, do pico do ponto contra o da faixa.
fn colour_detail(per_ms: &PerMs, points: &[(usize, usize)]) -> Vec<u8> {
    let magnitude = |at: usize| {
        f64::from(per_ms.top[at])
            .abs()
            .max(f64::from(per_ms.bottom[at]).abs())
            .min(32767.0)
    };
    let loudest = (0..per_ms.len()).map(magnitude).fold(0.0, f64::max);
    let most = |values: &[i16]| f32::from(values.iter().copied().fold(0, i16::max));
    points
        .iter()
        .flat_map(|&(first, last)| {
            let (red, green, blue) = detail_colour(
                most(window(&per_ms.detail[0], first, last, 12)),
                most(window(&per_ms.detail[1], first, last, 1)),
                most(window(&per_ms.detail[2], first, last, 0)),
            );
            let top = per_ms.top[first..=last].iter().copied().max().unwrap_or(0);
            let bottom = per_ms.bottom[first..=last]
                .iter()
                .copied()
                .min()
                .unwrap_or(0);
            let peak = f64::from(top)
                .abs()
                .max(f64::from(bottom).abs())
                .min(32767.0);
            let height = if loudest < 1.0 {
                0
            } else {
                u16::from(height_of(peak, loudest)) & 31
            };
            ((red << 13) | (green << 10) | (blue << 7) | (height << 2)).to_be_bytes()
        })
        .collect()
}

/// As três cores de 3 bits de um ponto de detalhe a partir dos picos das bandas: escaladas pela mais
/// alta, médio puxado para baixo quando grave ou agudo são fortes, azul levantado em um terço. Cores
/// escuras demais acendem só a banda que liderou.
fn detail_colour(low: f32, mid: f32, high: f32) -> (u16, u16, u16) {
    let loudest = low.max(mid).max(high);
    let (red, green, blue) = if loudest == 0.0 {
        (255.0_f32, 255.0_f32, 255.0_f32)
    } else {
        let blue = (high * 255.0 / loudest).clamp(0.0, 255.0);
        let (mut red, mut green) = (low * 255.0 / loudest, mid * 255.0 / loudest);
        if blue < 64.0 {
            let shared = green * red / 765.0 * (1.0 - blue / 64.0);
            red -= shared;
            green -= shared;
        }
        green += green * -0.002_343_75 * red.max(blue).min(128.0);
        (red, green, 1.3 * blue)
    };
    let [red, green, blue] = [red, green, blue].map(|c| c.clamp(0.0, 255.0).trunc() as u16);
    if red < 32 && green < 32 && blue < 32 {
        let led = red.max(green).max(blue);
        return (
            u16::from(red == led),
            u16::from(green == led),
            u16::from(blue == led),
        );
    }
    (red >> 5, green >> 5, blue >> 5)
}

/// Altura de 0 a 31 de um pico contra o mais alto: a lei quadrática do Rekordbox.
fn height_of(peak: f64, loudest: f64) -> u8 {
    ((peak * 32767.0 / loudest).trunc().powi(2) * 2.932_745_123_302_746_6e-8).trunc() as u8
}

/// Os milissegundos de uma coluna alargados de `pad` para cada lado, dentro da faixa.
fn window(values: &[i16], first: usize, last: usize, pad: usize) -> &[i16] {
    let end = (last + pad).min(values.len().saturating_sub(1));
    &values[first.saturating_sub(pad)..=end]
}

/// As ondas prontas, já na forma de bytes de cada seção.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waveforms {
    /// 400 bytes: cor (3 bits altos) e altura (5 bits baixos, 2 a 25).
    pub pwav: Vec<u8>,
    /// 100 bytes: altura de 1 a 15.
    pub pwv2: Vec<u8>,
    /// 1 byte por bloco de 1/150 s: cor (3 bits altos, 0 a 7) e altura (5 bits baixos).
    pub pwv3: Vec<u8>,
    /// 6 bytes por coluna, 1200 colunas.
    pub pwv4: Vec<u8>,
    /// 2 bytes por 1/150 s: `rrrgggbbbhhhhh00`.
    pub pwv5: Vec<u8>,
    /// 3 bytes por coluna (grave, médio, agudo), 1200 colunas.
    pub pwv6: Vec<u8>,
    /// 3 bytes por 1/150 s (grave, médio, agudo).
    pub pwv7: Vec<u8>,
    /// Ganho de cada banda × 100.
    pub pwvc: [u16; 3],
}

impl Waveforms {
    /// Número de entradas das ondas de detalhe.
    #[must_use]
    pub fn detail_len(&self) -> usize {
        self.pwv5.len() / 2
    }

    /// Seções do arquivo `.DAT`: `PWAV` e `PWV2`.
    #[must_use]
    pub fn dat_sections(&self) -> [Section; 2] {
        [
            preview_section(*b"PWAV", PWAV_COLUMNS, &self.pwav),
            preview_section(*b"PWV2", PWV2_COLUMNS, &self.pwv2),
        ]
    }

    /// `PWV3` do arquivo `.EXT`.
    #[must_use]
    pub fn pwv3_section(&self) -> Section {
        scroll_section(*b"PWV3", 1, self.pwv3.len(), 0x0096_0000, &self.pwv3)
    }

    /// `PWV5` do arquivo `.EXT`.
    #[must_use]
    pub fn pwv5_section(&self) -> Section {
        scroll_section(*b"PWV5", 2, self.detail_len(), 0x0096_0305, &self.pwv5)
    }

    /// `PWV4` do arquivo `.EXT`.
    #[must_use]
    pub fn pwv4_section(&self) -> Section {
        scroll_section(*b"PWV4", 6, OVERVIEW_COLUMNS, 0, &self.pwv4)
    }

    /// Seções do arquivo `.2EX`, na ordem do Rekordbox: `PWV7`, `PWV6`, `PWVC`.
    #[must_use]
    pub fn extra_sections(&self) -> [Section; 3] {
        let mut gains = Vec::with_capacity(6);
        for g in self.pwvc {
            gains.extend_from_slice(&g.to_be_bytes());
        }
        [
            scroll_section(*b"PWV7", 3, self.detail_len(), 0x0096_0000, &self.pwv7),
            Section {
                fourcc: *b"PWV6",
                header_extra: [3u32.to_be_bytes(), be32(OVERVIEW_COLUMNS)].concat(),
                payload: self.pwv6.clone(),
            },
            Section {
                fourcc: *b"PWVC",
                header_extra: vec![0, 0],
                payload: gains,
            },
        ]
    }
}

fn be32(n: usize) -> [u8; 4] {
    u32::try_from(n).unwrap_or(u32::MAX).to_be_bytes()
}

fn preview_section(fourcc: [u8; 4], len: usize, payload: &[u8]) -> Section {
    Section {
        fourcc,
        header_extra: [be32(len), 0x0001_0000_u32.to_be_bytes()].concat(),
        payload: payload.to_vec(),
    }
}

fn scroll_section(
    fourcc: [u8; 4],
    entry_bytes: u32,
    entries: usize,
    tail: u32,
    payload: &[u8],
) -> Section {
    Section {
        fourcc,
        header_extra: [entry_bytes.to_be_bytes(), be32(entries), tail.to_be_bytes()].concat(),
        payload: payload.to_vec(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::fmt::Write;

    fn sine(rate: u32, secs: f64, hz: f64, amp: f32) -> Vec<f32> {
        let n = (secs * f64::from(rate)) as usize;
        (0..n)
            .map(|i| amp * (2.0 * PI * hz * i as f64 / f64::from(rate)).sin() as f32)
            .collect()
    }

    fn build(samples: &[f32], rate: u32) -> Waveforms {
        let mut b = WaveformBuilder::new(rate).unwrap();
        // Em pedaços de tamanho estranho: o resultado não pode depender disso.
        for chunk in samples.chunks(1001) {
            b.push(chunk);
        }
        b.finish().unwrap()
    }

    #[test]
    fn tamanhos_seguem_o_rekordbox() {
        let w = build(&sine(44100, 10.0, 440.0, 0.5), 44100);
        assert_eq!(w.pwav.len(), 400);
        assert_eq!(w.pwv2.len(), 100);
        assert_eq!(w.detail_len(), 1500);
        assert_eq!(w.pwv3.len(), 1500);
        assert_eq!(w.pwv5.len(), 3000);
        assert_eq!(w.pwv7.len(), 4500);
        assert_eq!(w.pwv4.len(), 7200);
        assert_eq!(w.pwv6.len(), 3600);
    }

    #[test]
    fn duracao_nao_multipla_arredonda_para_cima() {
        // 147,75 s a 44,1 kHz: o mesmo número de entradas de uma faixa real (22163).
        let frames = (147.75 * 44100.0) as usize;
        let mut b = WaveformBuilder::new(44100).unwrap();
        b.push(&vec![0.1; frames]);
        let w = b.finish().unwrap();
        assert_eq!(w.detail_len(), 22163);
    }

    #[test]
    fn silencio_e_branco_e_sem_altura() {
        let w = build(&vec![0.0; 44100 * 2], 44100);
        assert!(w.pwv3.iter().all(|b| *b == 0xe0));
        assert!(w.pwv5.chunks(2).all(|c| c == [0xff, 0x80]));
        assert!(w.pwv7.iter().all(|b| *b == 0));
    }

    #[test]
    fn grave_e_agudo_ganham_cores_diferentes() {
        let grave = build(&sine(44100, 4.0, 60.0, 0.8), 44100);
        let agudo = build(&sine(44100, 4.0, 6000.0, 0.8), 44100);
        let meio = |w: &Waveforms| w.pwv3[w.pwv3.len() / 2] >> 5;
        assert!(
            meio(&grave) < meio(&agudo),
            "grave deve ser mais escuro que agudo"
        );
        // Vermelho (grave) domina no grave; azul (agudo) no agudo.
        let rgb = |w: &Waveforms| {
            let i = (w.pwv5.len() / 2) & !1;
            let v = u16::from_be_bytes([w.pwv5[i], w.pwv5[i + 1]]);
            (v >> 13, (v >> 10) & 7, (v >> 7) & 7)
        };
        let (r, _, b) = rgb(&grave);
        assert!(r > b);
        let (r, _, b) = rgb(&agudo);
        assert!(b > r);
    }

    #[test]
    fn valores_ficam_nas_faixas_do_rekordbox() {
        let w = build(&sine(44100, 6.0, 200.0, 0.9), 44100);
        assert!(
            w.pwav
                .iter()
                .all(|b| (2..=25).contains(&(b & 31)) && (b >> 5) <= 5)
        );
        assert!(w.pwv2.iter().all(|b| (1..=15).contains(b)));
        assert!(w.pwv4.chunks(6).all(|c| c[2..].iter().all(|b| *b <= 127)));
        assert!(w.pwvc.iter().all(|g| (80..=500).contains(g)));
    }

    #[test]
    fn independe_do_tamanho_dos_pedacos() {
        let s = sine(44100, 3.0, 300.0, 0.7);
        let a = build(&s, 44100);
        let mut b = WaveformBuilder::new(44100).unwrap();
        b.push(&s);
        assert_eq!(a, b.finish().unwrap());
    }

    #[test]
    fn estereo_intercalado_equivale_a_quadros() {
        let s = sine(44100, 2.0, 100.0, 0.6);
        let mut mono = WaveformBuilder::new(44100).unwrap();
        mono.push(&s);
        let dobrado: Vec<f32> = s.iter().flat_map(|x| [*x, *x]).collect();
        let mut est = WaveformBuilder::new(44100).unwrap();
        est.push_interleaved(&dobrado, 2);
        assert_eq!(mono.finish().unwrap(), est.finish().unwrap());
    }

    #[test]
    fn entradas_invalidas() {
        assert_eq!(
            WaveformBuilder::new(100).unwrap_err(),
            WaveformError::BadRate(100)
        );
        let b = WaveformBuilder::new(44100).unwrap();
        assert_eq!(b.finish().unwrap_err(), WaveformError::Empty);
    }

    #[test]
    fn cabecalhos_das_secoes_como_nos_arquivos_reais() {
        let w = build(&sine(44100, 2.0, 100.0, 0.5), 44100);
        let hex = |s: &Section| {
            s.header_extra.iter().fold(String::new(), |mut acc, b| {
                let _ = write!(acc, "{b:02x}");
                acc
            })
        };
        let [pwav, pwv2] = w.dat_sections();
        assert_eq!(hex(&pwav), "0000019000010000");
        assert_eq!(hex(&pwv2), "0000006400010000");
        assert_eq!(
            hex(&w.pwv3_section()),
            format!("00000001{:08x}00960000", w.detail_len())
        );
        assert_eq!(
            hex(&w.pwv5_section()),
            format!("00000002{:08x}00960305", w.detail_len())
        );
        assert_eq!(hex(&w.pwv4_section()), "00000006000004b000000000");
        let [detail, overview, gains] = w.extra_sections();
        assert_eq!(
            hex(&detail),
            format!("00000003{:08x}00960000", w.detail_len())
        );
        assert_eq!(hex(&overview), "00000003000004b0");
        assert_eq!(hex(&gains), "0000");
        assert_eq!(gains.payload.len(), 6);
    }
}
