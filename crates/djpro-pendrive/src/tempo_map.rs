//! Grade de batidas de andamento variável (`PQTZ` com BPM diferente por batida).
//!
//! O Rekordbox grava uma grade assim quando o DJ marca mudanças de andamento. O formato é o
//! mesmo da grade fixa (cada batida leva o seu BPM, veja [`Beat::tempo_x100`]); aqui só se
//! calcula os instantes a partir de um mapa de andamento. Não validado em aparelho: a leitura da
//! grade variável pelo CDJ/XDJ será conferida no teste de hardware.

use crate::anlz::{Beat, BeatGrid};

/// Um trecho de andamento: vale a partir de `start_ms` até o próximo trecho.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempoSegment {
    pub start_ms: f64,
    pub bpm: f64,
}

/// Por que um mapa de andamento foi recusado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TempoMapError {
    #[error("o mapa de andamento está vazio")]
    Empty,
    #[error("BPM fora de 20–300 ou inválido no trecho {0}")]
    BadBpm(usize),
    #[error("os trechos precisam estar em ordem crescente de tempo (trecho {0})")]
    NotSorted(usize),
}

/// Monta a grade de um mapa de andamento.
///
/// `downbeat_ms` é um tempo 1 dentro do primeiro trecho. A grade se estende para trás com o BPM
/// do primeiro trecho até a primeira batida a partir de 0 ms e para a frente até `duration_ms`.
/// Um trecho começa na primeira batida cujo instante alcança o `start_ms` dele (a mudança cai
/// sempre numa batida, nunca entre duas). Cada batida leva o BPM do trecho em que está.
///
/// # Errors
///
/// Mapa vazio, BPM fora de 20–300 ou trechos fora de ordem.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "BPM limitado a 20–300 e instantes a partir de 0: as conversões cabem"
)]
pub fn variable_grid(
    segments: &[TempoSegment],
    downbeat_ms: f64,
    duration_ms: u32,
) -> Result<BeatGrid, TempoMapError> {
    let first = segments.first().ok_or(TempoMapError::Empty)?;
    for (i, s) in segments.iter().enumerate() {
        if !(s.bpm.is_finite() && (20.0..=300.0).contains(&s.bpm)) {
            return Err(TempoMapError::BadBpm(i));
        }
        if !s.start_ms.is_finite() || (i > 0 && s.start_ms <= segments[i - 1].start_ms) {
            return Err(TempoMapError::NotSorted(i));
        }
    }
    // Para trás: batidas do primeiro trecho, a partir do tempo 1 dado.
    let period0 = 60_000.0 / first.bpm;
    let back = ((-0.5 - downbeat_ms) / period0).ceil().min(0.0);
    let mut beats = Vec::new();
    let tempo = |bpm: f64| (bpm * 100.0).round() as u16;
    let mut k = back;
    while k < 0.0 {
        beats.push(Beat {
            number: (k as i64).rem_euclid(4) as u16 + 1,
            tempo_x100: tempo(first.bpm),
            time_ms: (downbeat_ms + k * period0).round().max(0.0) as u32,
        });
        k += 1.0;
    }
    // Para a frente: o passo de cada batida é o período do trecho em que ela começa.
    let (mut t, mut number, mut seg) = (downbeat_ms, 1_u16, 0_usize);
    while t <= f64::from(duration_ms) {
        while seg + 1 < segments.len() && t + 0.5 >= segments[seg + 1].start_ms {
            seg += 1;
        }
        let bpm = segments[seg].bpm;
        beats.push(Beat {
            number,
            tempo_x100: tempo(bpm),
            time_ms: t.round().max(0.0) as u32,
        });
        t += 60_000.0 / bpm;
        number = number % 4 + 1;
    }
    Ok(BeatGrid {
        offset_ms: 0,
        beats,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn seg(start_ms: f64, bpm: f64) -> TempoSegment {
        TempoSegment { start_ms, bpm }
    }

    #[test]
    fn um_trecho_igual_a_grade_fixa() {
        let v = variable_grid(&[seg(0.0, 120.0)], 250.0, 5000).unwrap();
        assert_eq!(v, BeatGrid::constant(120.0, 250.0, 5000));
    }

    #[test]
    fn muda_de_andamento_numa_batida() {
        // 120 BPM (500 ms) por 2 s, depois 150 BPM (400 ms).
        let g = variable_grid(&[seg(0.0, 120.0), seg(2000.0, 150.0)], 0.0, 4000).unwrap();
        let tempos: Vec<u32> = g.beats.iter().map(|b| b.time_ms).collect();
        assert_eq!(
            tempos,
            [0, 500, 1000, 1500, 2000, 2400, 2800, 3200, 3600, 4000]
        );
        assert_eq!(g.beats[3].tempo_x100, 12000);
        assert_eq!(g.beats[4].tempo_x100, 15000);
        let numeros: Vec<u16> = g.beats.iter().map(|b| b.number).collect();
        assert_eq!(numeros, [1, 2, 3, 4, 1, 2, 3, 4, 1, 2]);
        assert!(g.beats.windows(2).all(|w| w[0].time_ms < w[1].time_ms));
    }

    #[test]
    fn estende_para_tras_e_remonta_na_secao() {
        let g = variable_grid(&[seg(1100.0, 120.0), seg(3000.0, 90.0)], 1100.0, 6000).unwrap();
        assert_eq!(g.beats[0].time_ms, 100);
        assert_eq!(g.beats[0].number, 3);
        let s = g.to_section();
        assert_eq!(BeatGrid::from_section(&s).unwrap(), g);
    }

    #[test]
    fn recusa_mapas_invalidos() {
        assert_eq!(variable_grid(&[], 0.0, 1000), Err(TempoMapError::Empty));
        assert_eq!(
            variable_grid(&[seg(0.0, 10.0)], 0.0, 1000),
            Err(TempoMapError::BadBpm(0))
        );
        assert_eq!(
            variable_grid(&[seg(0.0, 120.0), seg(0.0, 130.0)], 0.0, 1000),
            Err(TempoMapError::NotSorted(1))
        );
    }
}
