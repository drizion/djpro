//! Detector de estrutura da música: transforma a onda de detalhe (`PWV7`) e a grade em frases
//! (Intro, Up, Down, Chorus, Outro) para o `PSSI` (spec §14.2.8, "Frases").
//!
//! Não decodifica áudio de novo: usa a `PWV7` que o pendrive já calcula (3 bytes por 1/150 s:
//! grave, médio e agudo), então custa milissegundos por faixa e nenhuma leitura de disco (§13.5).
//!
//! Método, simples de propósito (previsível e sem modelo):
//!
//! 1. a energia de cada **compasso** (4 batidas, a partir do primeiro tempo 1) é a média das três
//!    bandas, com o grave pesando mais (é o que marca o "drop");
//! 2. a música é cortada em blocos de **8 compassos** alinhados ao primeiro tempo 1 (a estrutura
//!    de música de pista cai nessa grade);
//! 3. blocos vizinhos de energia parecida são fundidos (diferença menor que 12 % da amplitude);
//! 4. o primeiro segmento é `Intro` e o último `Outro`; os do meio são `Chorus` se a energia está
//!    nos 30 % mais altos, senão `Down` (energia menor que a do segmento anterior: respiro) ou
//!    `Up` (subida).
//!
//! É uma heurística: acerta bem em música eletrônica de estrutura regular e erra em música sem
//! compasso fixo. Devolve `None` quando não há o que dizer (grade vazia, música curta, sem
//! variação), e nesse caso nenhum `PSSI` é gravado.

use crate::anlz::BeatGrid;
use crate::phrases::{HighKind, Mood, PhraseEntry, SongStructure};

/// Blocos de 8 compassos (32 batidas).
const BLOCK_BEATS: usize = 32;
/// Diferença de energia (fração da amplitude da faixa) abaixo da qual blocos vizinhos se fundem.
const MERGE_BELOW: f64 = 0.12;
/// A partir deste nível (0 a 1) um segmento do meio é `Chorus`.
const CHORUS_LEVEL: f64 = 0.7;

/// Estrutura de uma faixa, ou `None` se não houver o que gravar. `pwv7` são as entradas de 1/150 s
/// (3 bytes cada: grave, médio, agudo).
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    reason = "somas e contagens pequenas (no máximo alguns milhões): cabem em f64 sem perda"
)]
pub fn detect(pwv7: &[u8], grid: &BeatGrid) -> Option<SongStructure> {
    let beats = &grid.beats;
    let first = beats.iter().position(|b| b.number == 1)?;
    // Entradas do `PWV7` por milissegundo: 150 por segundo.
    let entries = pwv7.len() / 3;
    let energy_between = |from_ms: u32, to_ms: u32| -> f64 {
        let a = (u64::from(from_ms) * 150 / 1000) as usize;
        let b = ((u64::from(to_ms) * 150 / 1000) as usize).min(entries);
        if a >= b {
            return 0.0;
        }
        let sum: u64 = pwv7[a * 3..b * 3]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| 2 * u64::from(c[0]) + u64::from(c[1]) + u64::from(c[2]))
            .sum();
        sum as f64 / ((b - a) as f64 * 4.0)
    };

    // Blocos completos de 32 batidas a partir de `first`; a sobra no fim é ignorada para a
    // energia, mas a última frase vai até o fim da grade.
    let total = beats.len() - first;
    let n_blocks = total / BLOCK_BEATS;
    if n_blocks < 3 {
        return None;
    }
    let block_energy: Vec<f64> = (0..n_blocks)
        .map(|k| {
            let i = first + k * BLOCK_BEATS;
            let end = beats
                .get(i + BLOCK_BEATS)
                .map_or(beats[beats.len() - 1].time_ms, |b| b.time_ms);
            energy_between(beats[i].time_ms, end)
        })
        .collect();
    let (min, max) = block_energy
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &e| (lo.min(e), hi.max(e)));
    if max - min < 1.0 || max <= 0.0 {
        return None;
    }
    let range = max - min;

    // Fusão de vizinhos parecidos: cada segmento é (bloco inicial, energia média, nº de blocos).
    let mut segments: Vec<(usize, f64, usize)> = Vec::new();
    for (k, &e) in block_energy.iter().enumerate() {
        match segments.last_mut() {
            Some((_, mean, n)) if (e - *mean).abs() / range < MERGE_BELOW => {
                *mean = (*mean * *n as f64 + e) / (*n as f64 + 1.0);
                *n += 1;
            }
            _ => segments.push((k, e, 1)),
        }
    }
    if segments.len() < 3 {
        return None;
    }

    let level = |e: f64| (e - min) / range;
    let last = segments.len() - 1;
    let mut out = Vec::with_capacity(segments.len());
    for (i, &(block, e, _)) in segments.iter().enumerate() {
        let kind = if i == 0 {
            HighKind::Intro
        } else if i == last {
            HighKind::Outro
        } else if level(e) >= CHORUS_LEVEL {
            HighKind::Chorus
        } else if e < segments[i - 1].1 {
            HighKind::Down
        } else {
            HighKind::Up
        };
        let beat = u16::try_from(first + block * BLOCK_BEATS + 1).ok()?;
        out.push(PhraseEntry::high(u16::try_from(i + 1).ok()?, beat, kind));
    }
    Some(SongStructure {
        mood: Mood::High,
        // A última frase vai até a última batida completa da grade.
        end_beat: u16::try_from(first + n_blocks * BLOCK_BEATS + 1).ok()?,
        bank: 0,
        entries: out,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::print_stdout)]
mod tests {
    use super::*;

    /// Grade de 120 BPM (500 ms por batida) com `n` batidas, tempo 1 na primeira.
    fn grade(n: u32) -> BeatGrid {
        BeatGrid::constant(120.0, 0.0, n * 500)
    }

    /// `PWV7` com a energia (valor de 0 a 31) de cada bloco de 32 batidas (16 s = 2400 entradas).
    fn onda(blocos: &[u8]) -> Vec<u8> {
        blocos
            .iter()
            .flat_map(|&v| std::iter::repeat_n([v, v, v], 2400).flatten())
            .collect()
    }

    fn tipos(s: &SongStructure) -> Vec<u16> {
        s.entries.iter().map(|e| e.kind).collect()
    }

    #[test]
    fn faixa_de_pista_vira_intro_up_chorus_down_chorus_outro() {
        //          intro    up      chorus   down    chorus   outro
        let v = [4, 4, 12, 12, 30, 30, 10, 10, 30, 30, 4, 4];
        let s = detect(&onda(&v), &grade(12 * 32 + 1)).unwrap();
        assert_eq!(tipos(&s), vec![1, 2, 5, 3, 5, 6]);
        let comeco: Vec<u16> = s.entries.iter().map(|e| e.beat).collect();
        assert_eq!(comeco, vec![1, 65, 129, 193, 257, 321]);
        assert_eq!(s.end_beat, 385);
    }

    #[test]
    fn indices_comecam_em_um_e_sao_seguidos() {
        let v = [4, 4, 12, 12, 30, 30, 4, 4];
        let s = detect(&onda(&v), &grade(8 * 32 + 1)).unwrap();
        let idx: Vec<u16> = s.entries.iter().map(|e| e.index).collect();
        assert_eq!(
            idx,
            (1..=u16::try_from(s.entries.len()).unwrap()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn sem_variacao_ou_musica_curta_nao_gera_frases() {
        assert!(detect(&onda(&[10; 8]), &grade(8 * 32 + 1)).is_none());
        assert!(detect(&onda(&[4, 30]), &grade(65)).is_none());
        assert!(detect(&[], &BeatGrid::default()).is_none());
    }

    #[test]
    fn frases_caem_sempre_no_tempo_um() {
        let v = [4, 4, 12, 12, 30, 30, 4, 4];
        let g = grade(8 * 32 + 1);
        let s = detect(&onda(&v), &g).unwrap();
        for e in &s.entries {
            assert_eq!(g.beats[usize::from(e.beat) - 1].number, 1);
        }
    }

    /// Custo por faixa de 8 minutos (72 mil entradas de onda). Rode com `--ignored --nocapture`.
    #[test]
    #[ignore = "benchmark"]
    fn bench_deteccao() {
        let blocos: Vec<u8> = (0..30u32).map(|i| ((i * 7) % 28) as u8 + 2).collect();
        let (w, g) = (onda(&blocos), grade(30 * 32 + 1));
        let t = std::time::Instant::now();
        let n = 1000;
        for _ in 0..n {
            std::hint::black_box(detect(&w, &g));
        }
        println!("detect: {:?} por faixa", t.elapsed() / n);
    }
}
