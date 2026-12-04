//! Similaridade básica entre faixas (spec §7.6, MVP): timbre (vetor de [`crate::timbre`]),
//! BPM e tom, numa soma ponderada que o DJ ajusta.
//!
//! O timbre é comparado depois de padronizar cada dimensão pela biblioteca inteira (média 0,
//! desvio 1), para nenhuma característica dominar só por ter números maiores. A semelhança é o
//! cosseno entre os vetores padronizados (abaixo de 0 conta como 0). O BPM aceita meio e dobro
//! tempo (128 ≈ 64). O tom usa a roda Camelot.

use djpro_core::keys::{Camelot, KeyRelation};

/// Uma faixa que pode entrar no resultado.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: i64,
    /// Vetor de timbre (vazio = ainda não analisada; a faixa fica de fora).
    pub vector: Vec<f32>,
    pub bpm: Option<f64>,
    pub key: Option<Camelot>,
}

/// Pesos de cada dimensão (0 = ignora).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weights {
    pub timbre: f32,
    pub bpm: f32,
    pub key: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            timbre: 1.0,
            bpm: 0.5,
            key: 0.3,
        }
    }
}

/// Uma faixa parecida, com o porquê.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// Posição em `candidates`.
    pub index: usize,
    /// Pontuação final, 0 a 1.
    pub score: f32,
    /// Semelhança de timbre, 0 a 1.
    pub timbre: f32,
    /// Semelhança de BPM, 0 a 1 (`None` se falta o BPM de um dos lados).
    pub bpm: Option<f32>,
    /// Relação de tom (`None` se falta o tom de um dos lados).
    pub key: Option<KeyRelation>,
}

/// Diferença de andamento que ainda conta pela metade (5% → ~0,37).
const BPM_SCALE: f64 = 0.05;

/// Semelhança de BPM, aceitando meio e dobro tempo.
#[must_use]
pub fn bpm_similarity(a: f64, b: f64) -> f32 {
    if a <= 0.0 || b <= 0.0 {
        return 0.0;
    }
    let r = (b / a).ln();
    let ln2 = std::f64::consts::LN_2;
    let d = [r, r - ln2, r + ln2]
        .iter()
        .map(|x| x.abs())
        .fold(f64::INFINITY, f64::min);
    #[allow(clippy::cast_possible_truncation)]
    {
        (-(d / BPM_SCALE).powi(2)).exp() as f32
    }
}

const fn key_score(r: KeyRelation) -> f32 {
    match r {
        KeyRelation::Same => 1.0,
        KeyRelation::Compatible => 0.8,
        KeyRelation::Clash => 0.0,
    }
}

/// Melhor relação entre o tom do candidato e os tons das faixas de referência.
fn best_relation(key: Camelot, refs: &[Camelot]) -> Option<KeyRelation> {
    refs.iter()
        .map(|r| r.relation(key))
        .max_by(|a, b| key_score(*a).total_cmp(&key_score(*b)))
}

/// Média e desvio de cada dimensão, sobre os candidatos com vetor completo.
#[allow(clippy::cast_precision_loss)]
fn stats(cands: &[Candidate], dims: usize) -> (Vec<f32>, Vec<f32>) {
    let rows: Vec<&Vec<f32>> = cands
        .iter()
        .map(|c| &c.vector)
        .filter(|v| v.len() == dims)
        .collect();
    let n = rows.len().max(1) as f32;
    let mean: Vec<f32> = (0..dims)
        .map(|d| rows.iter().map(|v| v[d]).sum::<f32>() / n)
        .collect();
    let std: Vec<f32> = (0..dims)
        .map(|d| {
            let var = rows.iter().map(|v| (v[d] - mean[d]).powi(2)).sum::<f32>() / n;
            var.sqrt().max(1e-6)
        })
        .collect();
    (mean, std)
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na < 1e-9 || nb < 1e-9 {
        0.0
    } else {
        dot / (na * nb)
    }
}

/// As `limit` faixas mais parecidas com as de `query` (posições em `cands`), da mais para a
/// menos parecida. As próprias faixas de referência ficam de fora. Sem vetor de timbre na
/// referência, o resultado é vazio.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn rank(cands: &[Candidate], query: &[usize], weights: &Weights, limit: usize) -> Vec<Match> {
    let Some(dims) = query
        .iter()
        .filter_map(|&i| cands.get(i))
        .map(|c| c.vector.len())
        .find(|l| *l > 0)
    else {
        return Vec::new();
    };
    let (mean, std) = stats(cands, dims);
    let z = |v: &[f32]| -> Vec<f32> {
        v.iter()
            .zip(mean.iter().zip(&std))
            .map(|(x, (m, s))| (x - m) / s)
            .collect()
    };
    let refs: Vec<&Candidate> = query
        .iter()
        .filter_map(|&i| cands.get(i))
        .filter(|c| c.vector.len() == dims)
        .collect();
    let mut center = vec![0f32; dims];
    for c in &refs {
        for (acc, x) in center.iter_mut().zip(z(&c.vector)) {
            *acc += x / refs.len() as f32;
        }
    }
    let ref_bpms: Vec<f64> = query
        .iter()
        .filter_map(|&i| cands.get(i)?.bpm)
        .filter(|b| *b > 0.0)
        .collect();
    let ref_keys: Vec<Camelot> = query.iter().filter_map(|&i| cands.get(i)?.key).collect();

    let mut out: Vec<Match> = cands
        .iter()
        .enumerate()
        .filter(|(i, c)| !query.contains(i) && c.vector.len() == dims)
        .map(|(index, c)| {
            let timbre = cosine(&center, &z(&c.vector)).max(0.0);
            let bpm = c.bpm.filter(|b| *b > 0.0).and_then(|b| {
                ref_bpms
                    .iter()
                    .map(|r| bpm_similarity(*r, b))
                    .max_by(f32::total_cmp)
            });
            let key = c.key.and_then(|k| best_relation(k, &ref_keys));
            let mut total = weights.timbre * timbre;
            let mut sum = weights.timbre;
            if let Some(b) = bpm {
                total += weights.bpm * b;
                sum += weights.bpm;
            }
            if let Some(k) = key {
                total += weights.key * key_score(k);
                sum += weights.key;
            }
            let score = if sum > 0.0 { total / sum } else { 0.0 };
            Match {
                index,
                score,
                timbre,
                bpm,
                key,
            }
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(limit);
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::float_cmp)]
mod tests {
    use super::*;

    fn cand(id: i64, v: &[f32], bpm: Option<f64>, key: Option<&str>) -> Candidate {
        Candidate {
            id,
            vector: v.to_vec(),
            bpm,
            key: key.and_then(Camelot::parse),
        }
    }

    #[test]
    fn bpm_accepts_half_and_double_time() {
        assert!((bpm_similarity(128.0, 128.0) - 1.0).abs() < 1e-6);
        assert!(bpm_similarity(128.0, 64.0) > 0.99);
        assert!(bpm_similarity(128.0, 131.0) > 0.7);
        assert!(bpm_similarity(128.0, 140.0) < 0.05);
        assert_eq!(bpm_similarity(0.0, 128.0), 0.0);
    }

    #[test]
    fn ranks_by_timbre_then_bpm_and_key() {
        let cands = vec![
            cand(1, &[1.0, 0.0, 0.0], Some(126.0), Some("8A")),
            // Timbre quase igual, BPM e tom combinam.
            cand(2, &[0.95, 0.05, 0.0], Some(126.0), Some("9A")),
            // Timbre quase igual, mas BPM longe e tom que não combina.
            cand(3, &[0.95, 0.0, 0.05], Some(140.0), Some("3B")),
            // Timbre oposto.
            cand(4, &[0.0, 1.0, 1.0], Some(126.0), Some("8A")),
            // Sem análise: fica de fora.
            cand(5, &[], Some(126.0), None),
            cand(6, &[0.5, 0.5, 0.5], None, None),
        ];
        let got = rank(&cands, &[0], &Weights::default(), 10);
        let ids: Vec<i64> = got.iter().map(|m| cands[m.index].id).collect();
        assert_eq!(ids[0], 2);
        assert!(!ids.contains(&1) && !ids.contains(&5));
        assert_eq!(got[0].key, Some(KeyRelation::Compatible));
        let three = got.iter().find(|m| cands[m.index].id == 3).unwrap();
        assert_eq!(three.key, Some(KeyRelation::Clash));
        assert!(three.score < got[0].score);
        let six = got.iter().find(|m| cands[m.index].id == 6).unwrap();
        assert_eq!((six.bpm, six.key), (None, None));

        // Só timbre: BPM e tom deixam de pesar.
        let only = Weights {
            timbre: 1.0,
            bpm: 0.0,
            key: 0.0,
        };
        let got = rank(&cands, &[0], &only, 2);
        assert_eq!(got.len(), 2);
        assert!((got[0].score - got[0].timbre).abs() < 1e-6);
    }

    #[test]
    fn several_references_and_no_vector() {
        let cands = vec![
            cand(1, &[1.0, 0.0], Some(120.0), None),
            cand(2, &[0.0, 1.0], Some(128.0), None),
            cand(3, &[0.7, 0.7], Some(128.0), None),
            cand(4, &[], None, None),
        ];
        let got = rank(&cands, &[0, 1], &Weights::default(), 5);
        assert_eq!(got.len(), 1);
        assert_eq!(cands[got[0].index].id, 3);
        assert_eq!(got[0].bpm, Some(1.0), "melhor BPM entre as referências");
        assert_eq!(rank(&cands, &[3], &Weights::default(), 5), vec![]);
    }
}
