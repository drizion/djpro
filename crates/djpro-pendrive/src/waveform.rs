//! Ondas das faixas (`PWAV`, `PWV2`, `PWV3`, `PWV4`, `PWV5`, `PWV6`, `PWV7`, `PWVC`).
//!
//! O aparelho só **desenha** o que está no arquivo; ele não recalcula nada. Por isso o que importa
//! é o formato (cabeçalhos, tamanhos, faixas de valores), que foi conferido contra os ANLZ reais.
//! Os valores vêm de um cálculo próprio, inspirado nas regras públicas do `rbxport`, e **não
//! reproduzem o Rekordbox número por número** (nível de evidência: formato real, valores
//! aproximados; veja `docs/FORMATO_PENDRIVE.md`).
//!
//! Uso: alimente [`WaveformBuilder`] com o áudio mono (`f32` entre −1 e 1) e chame `finish`.

// Conversões de nível de áudio para bytes: os valores são limitados antes de cada conversão.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use std::f64::consts::{FRAC_1_SQRT_2, PI};

use crate::anlz::Section;

/// Entradas por segundo das ondas de detalhe (`PWV3`, `PWV5`, `PWV7`).
pub const DETAIL_PER_SEC: u32 = 150;
/// Colunas da prévia azul (`PWAV`).
pub const PWAV_COLUMNS: usize = 400;
/// Colunas da prévia pequena (`PWV2`).
pub const PWV2_COLUMNS: usize = 100;
/// Colunas das prévias coloridas (`PWV4`, `PWV6`).
pub const OVERVIEW_COLUMNS: usize = 1200;

/// Taxas abaixo disto não rendem blocos de 1/150 s com amostras.
const MIN_RATE: u32 = 8000;

/// Erros ao montar as ondas.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WaveformError {
    #[error("taxa de amostragem {0} Hz fora do suportado")]
    BadRate(u32),
    #[error("áudio sem amostras")]
    Empty,
}

/// Filtro biquad (receita RBJ, Q = 1/√2).
#[derive(Debug, Clone)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn new(rate: u32, freq: f64, high_pass: bool) -> Self {
        // Frequência acima de Nyquist degenera o filtro; o limite deixa a banda inerte.
        let freq = freq.min(f64::from(rate) * 0.45);
        let w = 2.0 * PI * freq / f64::from(rate);
        let alpha = w.sin() / (2.0 * FRAC_1_SQRT_2);
        let cos = w.cos();
        let a0 = 1.0 + alpha;
        let (b0, b1) = if high_pass {
            (f64::midpoint(1.0, cos), -(1.0 + cos))
        } else {
            ((1.0 - cos) / 2.0, 1.0 - cos)
        };
        Self {
            b: [b0 / a0, b1 / a0, b0 / a0],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }

    fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Banda: filtros passa-alta e passa-baixa em série.
#[derive(Debug, Clone)]
struct Band(Vec<Biquad>);

impl Band {
    fn new(rate: u32, high_pass: Option<f64>, low_pass: Option<f64>) -> Self {
        let mut filters = Vec::new();
        if let Some(f) = high_pass {
            filters.push(Biquad::new(rate, f, true));
        }
        if let Some(f) = low_pass {
            filters.push(Biquad::new(rate, f, false));
        }
        Self(filters)
    }

    fn process(&mut self, x: f64) -> f64 {
        self.0.iter_mut().fold(x, |v, f| f.process(v))
    }
}

/// Resumo de um bloco de 1/150 s.
#[derive(Debug, Clone, Copy, Default)]
struct Block {
    max: f32,
    min: f32,
    peak: f32,
    sum_abs: f64,
    count: u32,
    /// Pico das bandas de detalhe: grave (< 150 Hz), médio e agudo.
    detail: [f32; 3],
    /// Pico das três bandas das ondas 3-band.
    three: [f32; 3],
    /// Pico do grave (< 400 Hz) da prévia colorida.
    bass: f32,
}

/// Monta as ondas de uma faixa a partir do áudio mono.
#[derive(Debug)]
pub struct WaveformBuilder {
    rate: u32,
    samples: u64,
    current: Option<(u64, Block)>,
    blocks: Vec<Block>,
    detail: [Band; 3],
    three: [Band; 3],
    bass: Band,
}

impl WaveformBuilder {
    pub fn new(rate: u32) -> Result<Self, WaveformError> {
        if rate < MIN_RATE {
            return Err(WaveformError::BadRate(rate));
        }
        Ok(Self {
            rate,
            samples: 0,
            current: None,
            blocks: Vec::new(),
            detail: [
                Band::new(rate, None, Some(150.0)),
                Band::new(rate, Some(300.0), Some(3000.0)),
                Band::new(rate, Some(1500.0), None),
            ],
            three: [
                Band::new(rate, None, Some(300.0)),
                Band::new(rate, Some(250.0), Some(1200.0)),
                Band::new(rate, Some(3000.0), Some(9000.0)),
            ],
            bass: Band::new(rate, None, Some(400.0)),
        })
    }

    /// Acrescenta amostras (mono, −1 a 1).
    pub fn push(&mut self, samples: &[f32]) {
        for &s in samples {
            let index = self.samples * u64::from(DETAIL_PER_SEC) / u64::from(self.rate);
            self.samples += 1;
            let x = f64::from(s.clamp(-1.0, 1.0));
            let mut block = match self.current.take() {
                Some((i, b)) if i == index => b,
                Some((_, b)) => {
                    self.blocks.push(b);
                    Block::default()
                }
                None => Block::default(),
            };
            let abs = x.abs() as f32;
            block.max = block.max.max(s.clamp(-1.0, 1.0));
            block.min = block.min.min(s.clamp(-1.0, 1.0));
            block.peak = block.peak.max(abs);
            block.sum_abs += f64::from(abs);
            block.count += 1;
            for (i, band) in self.detail.iter_mut().enumerate() {
                block.detail[i] = block.detail[i].max(band.process(x).abs() as f32);
            }
            for (i, band) in self.three.iter_mut().enumerate() {
                block.three[i] = block.three[i].max(band.process(x).abs() as f32);
            }
            block.bass = block.bass.max(self.bass.process(x).abs() as f32);
            self.current = Some((index, block));
        }
    }

    /// Fecha o cálculo.
    pub fn finish(mut self) -> Result<Waveforms, WaveformError> {
        if let Some((_, b)) = self.current.take() {
            self.blocks.push(b);
        }
        if self.blocks.is_empty() {
            return Err(WaveformError::Empty);
        }
        Ok(Waveforms::from_blocks(&self.blocks))
    }
}

/// As ondas prontas, já na forma de bytes de cada seção.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waveforms {
    /// 400 bytes: cor (3 bits altos) e altura (5 bits baixos, 2 a 25).
    pub pwav: Vec<u8>,
    /// 100 bytes: altura de 1 a 15.
    pub pwv2: Vec<u8>,
    /// 1 byte por 1/150 s: cor (3 bits altos, 0 a 7) e altura (5 bits baixos).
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

/// Limites dos ganhos das três bandas (`PWVC`).
const GAIN_CAP: [f64; 3] = [3.0, 3.0, 5.0];

impl Waveforms {
    /// Número de entradas das ondas de detalhe.
    #[must_use]
    pub fn detail_len(&self) -> usize {
        self.pwv3.len()
    }

    fn from_blocks(blocks: &[Block]) -> Self {
        let loudest = blocks.iter().map(|b| b.peak).fold(0.0_f32, f32::max);
        let norm = |p: f32| {
            if loudest > 0.0 {
                f64::from(p / loudest)
            } else {
                0.0
            }
        };

        let pwv3 = blocks
            .iter()
            .map(|b| {
                let x = norm(b.peak);
                let height = square_height(x);
                (whiteness(b) << 5) | height
            })
            .collect::<Vec<u8>>();

        let mut pwv5 = Vec::with_capacity(blocks.len() * 2);
        for b in blocks {
            let word = colour_word(b, norm(b.peak));
            pwv5.extend_from_slice(&word.to_be_bytes());
        }

        let pwv4 = overview(blocks, OVERVIEW_COLUMNS, |cols| {
            let mut out = Vec::with_capacity(6);
            out.push(signed_byte(cols.max));
            out.push(signed_byte(cols.min));
            out.push(unit_byte(cols.bass));
            for v in cols.detail {
                out.push(unit_byte(v));
            }
            out
        });

        let (bands_overview, bands_detail, gains) = three_band(blocks);
        let (pwav, pwv2) = previews(blocks);

        Self {
            pwav,
            pwv2,
            pwv3,
            pwv4,
            pwv5,
            pwv6: bands_overview,
            pwv7: bands_detail,
            pwvc: gains,
        }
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
        scroll_section(*b"PWV3", 1, self.detail_len(), 0x0096_0000, &self.pwv3)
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
                header_extra: [3u32.to_be_bytes(), 1200u32.to_be_bytes()].concat(),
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

/// Altura de 0 a 31 com lei quadrática sobre o nível relativo.
fn square_height(x: f64) -> u8 {
    (x * x * 31.5).clamp(0.0, 31.0) as u8
}

/// Cor de 0 a 7 do `PWV3`: quanto mais grave o bloco, menor; 7 = branco (agudo ou silêncio).
fn whiteness(b: &Block) -> u8 {
    if b.peak <= 0.0 {
        return 7;
    }
    let ratio = f64::from(b.detail[0] / b.peak);
    (0..7_u8)
        .find(|k| ratio >= 0.875 - f64::from(*k) / 8.0)
        .unwrap_or(7)
}

/// Palavra do `PWV5`: três cores de 3 bits, altura de 5 e dois bits zerados.
fn colour_word(b: &Block, level: f64) -> u16 {
    let height = u16::from(square_height(level));
    let loudest = b.detail.iter().copied().fold(0.0_f32, f32::max);
    let (r, g, bl) = if loudest <= 0.0 {
        (7_u16, 7_u16, 7_u16)
    } else {
        let scale = |v: f32| f64::from(v / loudest) * 255.0;
        let (mut red, mut green, mut blue) =
            (scale(b.detail[0]), scale(b.detail[1]), scale(b.detail[2]));
        if blue < 64.0 {
            let loss = green * red / 765.0 * (1.0 - blue / 64.0);
            red -= loss;
            green -= loss;
        }
        green *= 1.0 - 0.002_343_75 * red.max(blue).min(128.0);
        blue *= 1.3;
        let (red, green, blue) = (
            red.clamp(0.0, 255.0) as u16,
            green.clamp(0.0, 255.0) as u16,
            blue.clamp(0.0, 255.0) as u16,
        );
        if red < 32 && green < 32 && blue < 32 {
            // Tudo escuro demais para os 3 bits: só a banda que liderou acende.
            if b.detail[0] >= b.detail[1] && b.detail[0] >= b.detail[2] {
                (1, 0, 0)
            } else if b.detail[1] >= b.detail[2] {
                (0, 1, 0)
            } else {
                (0, 0, 1)
            }
        } else {
            (red >> 5, green >> 5, blue >> 5)
        }
    };
    (r << 13) | (g << 10) | (bl << 7) | (height << 2)
}

/// Valores de uma coluna das prévias, agregando vários blocos.
#[derive(Debug, Clone, Copy, Default)]
struct Column {
    max: f32,
    min: f32,
    bass: f32,
    detail: [f32; 3],
    three: [f32; 3],
    mean_abs: f64,
}

/// Agrega os blocos em `n` colunas e converte cada uma com `make`.
fn overview(blocks: &[Block], n: usize, make: impl Fn(&Column) -> Vec<u8>) -> Vec<u8> {
    columns(blocks, n).iter().flat_map(make).collect()
}

fn columns(blocks: &[Block], n: usize) -> Vec<Column> {
    let len = blocks.len();
    (0..n)
        .map(|c| {
            let start = (c * len / n).min(len - 1);
            let end = ((c + 1) * len / n).clamp(start + 1, len);
            let mut col = Column::default();
            let mut sum = 0.0;
            let mut count = 0_u64;
            for b in &blocks[start..end] {
                col.max = col.max.max(b.max);
                col.min = col.min.min(b.min);
                col.bass = col.bass.max(b.bass);
                for i in 0..3 {
                    col.detail[i] = col.detail[i].max(b.detail[i]);
                    col.three[i] = col.three[i].max(b.three[i]);
                }
                sum += b.sum_abs;
                count += u64::from(b.count);
            }
            col.mean_abs = if count > 0 { sum / count as f64 } else { 0.0 };
            col
        })
        .collect()
}

/// Pico de 0 a 1 como byte de 0 a 127 (escala de 16 bits dividida por 256, limitada).
fn unit_byte(v: f32) -> u8 {
    (f64::from(v) * 128.0).clamp(0.0, 127.0) as u8
}

/// Amostra de −1 a 1 como byte com sinal (complemento de dois).
fn signed_byte(v: f32) -> u8 {
    ((f64::from(v) * 128.0).clamp(-128.0, 127.0) as i8) as u8
}

/// `PWAV` e `PWV2`.
fn previews(blocks: &[Block]) -> (Vec<u8>, Vec<u8>) {
    let big = columns(blocks, PWAV_COLUMNS);
    let top = big.iter().map(|c| c.mean_abs).fold(0.0_f64, f64::max);
    let rel = |c: &Column| {
        if top > 0.0 {
            (c.mean_abs / top).sqrt()
        } else {
            0.0
        }
    };
    let pwav = big
        .iter()
        .map(|c| {
            let height = 2 + (rel(c) * 23.0).round() as u8;
            let low = f64::from(c.three[0]);
            let rest = f64::from(c.three[1]) + f64::from(c.three[2]);
            let share = if low + rest > 0.0 {
                rest / (low + rest)
            } else {
                0.0
            };
            let colour = (share * 5.0).round() as u8;
            (colour << 5) | height.min(25)
        })
        .collect();

    let small = columns(blocks, PWV2_COLUMNS);
    let top = small.iter().map(|c| c.mean_abs).fold(0.0_f64, f64::max);
    let pwv2 = small
        .iter()
        .map(|c| {
            let x = if top > 0.0 {
                (c.mean_abs / top).sqrt()
            } else {
                0.0
            };
            1 + (x * 14.0).round() as u8
        })
        .collect();
    (pwav, pwv2)
}

/// `PWV6`, `PWV7` e `PWVC`.
fn three_band(blocks: &[Block]) -> (Vec<u8>, Vec<u8>, [u16; 3]) {
    let cols = columns(blocks, OVERVIEW_COLUMNS);
    let mut means = [0.0_f64; 3];
    for c in &cols {
        for (m, v) in means.iter_mut().zip(c.three) {
            *m += f64::from(v);
        }
    }
    let target = means.iter().copied().fold(0.0_f64, f64::max);
    let mut gains = [1.0_f64; 3];
    for i in 0..3 {
        if means[i] > 0.0 {
            gains[i] = (target / means[i]).clamp(0.8, GAIN_CAP[i]);
        }
    }
    let pwvc = gains.map(|g| (g * 100.0) as u16);
    let byte =
        |level: f32, gain: f64| (f64::from(level) * 32767.0 * gain / 256.0).clamp(0.0, 255.0) as u8;

    let overview = cols
        .iter()
        .flat_map(|c| (0..3).map(move |i| (c.three[i], i)))
        .map(|(v, i)| byte(v, gains[i]))
        .collect();
    let detail = blocks
        .iter()
        .flat_map(|b| (0..3).map(move |i| (b.three[i], i)))
        .map(|(v, i)| byte(v, gains[i]))
        .collect();
    (overview, detail, pwvc)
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
