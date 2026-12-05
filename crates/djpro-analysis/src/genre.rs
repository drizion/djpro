//! Sugestão de gênero que aprende o vocabulário do DJ (spec §13.3, módulo "Gênero"): vizinhos
//! mais próximos (kNN) entre as faixas que ele já classificou, pelo timbre e pelo BPM.
//!
//! Não há modelo pré-treinado: os gêneros possíveis são os da biblioteca, e a sugestão melhora
//! a cada faixa classificada. O modelo de embeddings (ONNX) previsto na especificação pode
//! substituir o vetor de timbre depois, sem mudar esta lógica.
//!
//! - Cada dimensão do timbre é padronizada pela biblioteca (média 0, desvio 1); a semelhança é
//!   o cosseno (abaixo de 0 conta como 0), misturada à semelhança de BPM (meio/dobro aceitos).
//! - Votam os `k` vizinhos mais parecidos, com peso = semelhança². A confiança é a fatia de
//!   votos do vencedor, reduzida quando os vizinhos são pouco parecidos.

use crate::similarity::bpm_similarity;

/// Versão do algoritmo. Mudou → as sugestões antigas podem ser refeitas.
pub const GENRE_VERSION: &str = "genre-knn-1";

/// Vizinhos que votam.
const K: usize = 15;
/// Peso do BPM na semelhança (o resto é timbre).
const BPM_WEIGHT: f32 = 0.3;
/// Mínimo de faixas classificadas por gênero para ele poder ser sugerido.
pub const MIN_PER_GENRE: usize = 3;

/// Uma faixa já classificada.
#[derive(Debug, Clone)]
pub struct Labeled {
    pub vector: Vec<f32>,
    pub bpm: Option<f64>,
    /// Índice do gênero (o chamador guarda os nomes).
    pub genre: usize,
    /// Referência do chamador a esta faixa (ex.: o id), devolvida em [`Model::neighbors`].
    pub tag: i64,
}

/// Sugestão para uma faixa.
#[derive(Debug, Clone, PartialEq)]
pub struct Guess {
    pub genre: usize,
    /// 0.0 ..= 1.0
    pub confidence: f32,
    /// Outros gêneros com votos, do mais para o menos votado.
    pub alternatives: Vec<(usize, f32)>,
    /// Todos os gêneros com votos, do mais para o menos votado (o primeiro é `genre`). Serve para
    /// somar os votos por família.
    pub ranked: Vec<(usize, f32)>,
}

/// Modelo pronto para sugerir: vetores padronizados e normalizados (cosseno = produto escalar).
#[derive(Debug, Clone)]
pub struct Model {
    dims: usize,
    mean: Vec<f32>,
    std: Vec<f32>,
    rows: Vec<(Vec<f32>, Option<f64>, usize)>,
    tags: Vec<i64>,
    genres: usize,
}

#[allow(clippy::cast_precision_loss)]
fn stats(vectors: &[&[f32]], dims: usize) -> (Vec<f32>, Vec<f32>) {
    let n = vectors.len().max(1) as f32;
    let mean: Vec<f32> = (0..dims)
        .map(|d| vectors.iter().map(|v| v[d]).sum::<f32>() / n)
        .collect();
    let std = (0..dims)
        .map(|d| {
            let var = vectors
                .iter()
                .map(|v| (v[d] - mean[d]).powi(2))
                .sum::<f32>()
                / n;
            var.sqrt().max(1e-6)
        })
        .collect();
    (mean, std)
}

impl Model {
    /// Prepara o modelo. `library` são todos os vetores conhecidos (para a padronização); só os
    /// gêneros com ao menos [`MIN_PER_GENRE`] faixas entram. `None` se sobram menos de 2
    /// gêneros: não dá para escolher.
    #[must_use]
    pub fn fit(labeled: &[Labeled], library: &[&[f32]]) -> Option<Self> {
        let dims = labeled.iter().map(|l| l.vector.len()).find(|&d| d > 0)?;
        let genres = labeled.iter().map(|l| l.genre + 1).max().unwrap_or(0);
        let mut count = vec![0usize; genres];
        for l in labeled.iter().filter(|l| l.vector.len() == dims) {
            count[l.genre] += 1;
        }
        if count.iter().filter(|&&c| c >= MIN_PER_GENRE).count() < 2 {
            return None;
        }
        let all: Vec<&[f32]> = library
            .iter()
            .copied()
            .filter(|v| v.len() == dims)
            .collect();
        let (mean, std) = stats(&all, dims);
        let mut model = Self {
            dims,
            mean,
            std,
            rows: Vec::new(),
            tags: Vec::new(),
            genres,
        };
        let kept: Vec<&Labeled> = labeled
            .iter()
            .filter(|l| l.vector.len() == dims && count[l.genre] >= MIN_PER_GENRE)
            .collect();
        model.rows = kept
            .iter()
            .map(|l| (model.unit(&l.vector), l.bpm, l.genre))
            .collect();
        model.tags = kept.iter().map(|l| l.tag).collect();
        Some(model)
    }

    /// Faixas classificadas que entraram no modelo.
    #[must_use]
    pub fn size(&self) -> usize {
        self.rows.len()
    }

    /// Vetor padronizado e com norma 1.
    fn unit(&self, v: &[f32]) -> Vec<f32> {
        let z: Vec<f32> = v
            .iter()
            .zip(self.mean.iter().zip(&self.std))
            .map(|(x, (m, s))| (x - m) / s)
            .collect();
        let n = z.iter().map(|x| x * x).sum::<f32>().sqrt();
        if n < 1e-9 {
            z
        } else {
            z.into_iter().map(|x| x / n).collect()
        }
    }

    fn similarity(u: &[f32], bpm: Option<f64>, row: &(Vec<f32>, Option<f64>, usize)) -> f32 {
        let timbre = u
            .iter()
            .zip(&row.0)
            .map(|(a, b)| a * b)
            .sum::<f32>()
            .max(0.0);
        match (bpm, row.1) {
            (Some(a), Some(b)) if a > 0.0 && b > 0.0 => {
                (1.0 - BPM_WEIGHT) * timbre + BPM_WEIGHT * bpm_similarity(a, b)
            }
            _ => timbre,
        }
    }

    /// Votação entre os vizinhos de `u` (vetor já padronizado). `skip` deixa uma linha do
    /// modelo de fora (autoavaliação).
    fn vote(&self, u: &[f32], bpm: Option<f64>, skip: Option<usize>) -> Option<Guess> {
        let mut near: Vec<(f32, usize)> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != skip)
            .map(|(_, r)| (Self::similarity(u, bpm, r), r.2))
            .collect();
        let k = K.min(near.len());
        if k == 0 {
            return None;
        }
        near.select_nth_unstable_by(k - 1, |a, b| b.0.total_cmp(&a.0));
        near.truncate(k);
        let mut votes = vec![0f32; self.genres];
        for (s, g) in &near {
            votes[*g] += s * s;
        }
        let total: f32 = votes.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let mut ranked: Vec<(usize, f32)> = votes
            .iter()
            .enumerate()
            .filter(|(_, v)| **v > 0.0)
            .map(|(g, v)| (g, v / total))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        #[allow(clippy::cast_precision_loss)]
        let closeness = near.iter().map(|(s, _)| s).sum::<f32>() / k as f32;
        // Vizinhos pouco parecidos (média < 0,6) puxam a confiança para baixo.
        let damp = (closeness / 0.6).min(1.0);
        let (genre, share) = ranked[0];
        Some(Guess {
            genre,
            confidence: (share * damp).clamp(0.0, 1.0),
            alternatives: ranked[1..]
                .iter()
                .take(3)
                .map(|&(g, v)| (g, (v * damp).clamp(0.0, 1.0)))
                .collect(),
            ranked: ranked
                .iter()
                .map(|&(g, v)| (g, (v * damp).clamp(0.0, 1.0)))
                .collect(),
        })
    }

    /// Sugere o gênero de uma faixa.
    #[must_use]
    pub fn guess(&self, vector: &[f32], bpm: Option<f64>) -> Option<Guess> {
        if vector.len() != self.dims {
            return None;
        }
        self.vote(&self.unit(vector), bpm, None)
    }

    /// As `n` faixas classificadas mais parecidas com a faixa: (`tag`, gênero, semelhança 0–1).
    /// É o "por quê" do palpite: o DJ pode ouvir cada uma.
    #[must_use]
    pub fn neighbors(&self, vector: &[f32], bpm: Option<f64>, n: usize) -> Vec<(i64, usize, f32)> {
        if vector.len() != self.dims {
            return Vec::new();
        }
        let u = self.unit(vector);
        let mut near: Vec<(f32, usize)> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (Self::similarity(&u, bpm, r), i))
            .collect();
        near.sort_by(|a, b| b.0.total_cmp(&a.0));
        near.into_iter()
            .take(n)
            .map(|(s, i)| (self.tags[i], self.rows[i].2, s.clamp(0.0, 1.0)))
            .collect()
    }

    /// Pares de gêneros que o modelo troca entre si nas faixas já classificadas (autoavaliação
    /// como em [`Model::self_check`]): (gênero real, gênero votado, quantas), os mais comuns primeiro.
    #[must_use]
    pub fn confusions(&self, sample: usize) -> Vec<(usize, usize, u32)> {
        let step = (self.rows.len() / sample.max(1)).max(1);
        let mut pairs: std::collections::HashMap<(usize, usize), u32> =
            std::collections::HashMap::new();
        for (i, (u, bpm, g)) in self.rows.iter().enumerate().step_by(step) {
            if let Some(guess) = self.vote(u, *bpm, Some(i))
                && guess.genre != *g
            {
                *pairs.entry((*g, guess.genre)).or_default() += 1;
            }
        }
        // (a, b) e (b, a) são o mesmo par para o DJ.
        let mut merged: std::collections::HashMap<(usize, usize), u32> =
            std::collections::HashMap::new();
        for ((a, b), n) in pairs {
            *merged.entry((a.min(b), a.max(b))).or_default() += n;
        }
        let mut out: Vec<(usize, usize, u32)> =
            merged.into_iter().map(|((a, b), n)| (a, b, n)).collect();
        out.sort_by(|x, y| y.2.cmp(&x.2).then(x.0.cmp(&y.0)).then(x.1.cmp(&y.1)));
        out
    }

    /// Acerto por gênero: para cada gênero, quantas das suas faixas confirmadas o modelo
    /// acerta quando cada uma fica de fora do próprio voto (até `per_genre` faixas de cada,
    /// espalhadas). Devolve `(testadas, acertos)` na ordem dos índices de gênero.
    #[must_use]
    pub fn accuracy_by_genre(&self, per_genre: usize) -> Vec<(u32, u32)> {
        let mut by: Vec<Vec<usize>> = vec![Vec::new(); self.genres];
        for (i, r) in self.rows.iter().enumerate() {
            by[r.2].push(i);
        }
        by.iter()
            .map(|rows| {
                let step = (rows.len() / per_genre.max(1)).max(1);
                let (mut tried, mut hits) = (0u32, 0u32);
                for &i in rows.iter().step_by(step) {
                    let (u, bpm, g) = &self.rows[i];
                    if let Some(guess) = self.vote(u, *bpm, Some(i)) {
                        tried += 1;
                        hits += u32::from(guess.genre == *g);
                    }
                }
                (tried, hits)
            })
            .collect()
    }

    /// O grupo (família) que mais recebe votos, somando os gêneros de cada grupo. `groups[g]` é o
    /// grupo do gênero `g`.
    fn top_group(guess: &Guess, groups: &[usize]) -> Option<usize> {
        let mut sums: std::collections::HashMap<usize, f32> = std::collections::HashMap::new();
        for &(g, v) in &guess.ranked {
            *sums.entry(*groups.get(g)?).or_default() += v;
        }
        sums.into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(g, _)| g)
    }

    /// Como [`Model::accuracy_by_genre`], mas valendo acertar só o **grupo** (a família): `groups[g]`
    /// diz a que grupo pertence o gênero `g`. Devolve `(testadas, acertos)` por grupo, na ordem
    /// dos índices de grupo.
    #[must_use]
    pub fn accuracy_by_group(&self, per_group: usize, groups: &[usize]) -> Vec<(u32, u32)> {
        let n = groups.iter().max().map_or(0, |m| m + 1);
        let mut by: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, r) in self.rows.iter().enumerate() {
            if let Some(&g) = groups.get(r.2) {
                by[g].push(i);
            }
        }
        by.iter()
            .enumerate()
            .map(|(group, rows)| {
                let step = (rows.len() / per_group.max(1)).max(1);
                let (mut tried, mut hits) = (0u32, 0u32);
                for &i in rows.iter().step_by(step) {
                    let (u, bpm, _) = &self.rows[i];
                    if let Some(guess) = self.vote(u, *bpm, Some(i)) {
                        tried += 1;
                        hits += u32::from(Self::top_group(&guess, groups) == Some(group));
                    }
                }
                (tried, hits)
            })
            .collect()
    }

    /// Quanto o modelo acerta nas faixas que o DJ já classificou, deixando cada uma de fora
    /// do próprio voto (até `sample` faixas, espalhadas pela biblioteca). 0 a 1.
    #[must_use]
    pub fn self_check(&self, sample: usize) -> f32 {
        let step = (self.rows.len() / sample.max(1)).max(1);
        let (mut hits, mut tried) = (0u32, 0u32);
        for (i, (u, bpm, g)) in self.rows.iter().enumerate().step_by(step) {
            if let Some(guess) = self.vote(u, *bpm, Some(i)) {
                tried += 1;
                hits += u32::from(guess.genre == *g);
            }
        }
        #[allow(clippy::cast_precision_loss)]
        if tried == 0 {
            0.0
        } else {
            hits as f32 / tried as f32
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_precision_loss)]
mod tests {
    use super::*;

    /// Vetor de 6 dimensões em torno de um "centro" de gênero, com ruído determinístico.
    fn around(center: &[f32; 6], i: usize) -> Vec<f32> {
        center
            .iter()
            .enumerate()
            .map(|(d, c)| c + (((i * 7 + d * 13) % 11) as f32 - 5.0) * 0.05)
            .collect()
    }

    const HOUSE: [f32; 6] = [1.0, 0.0, 0.5, 0.2, 0.0, 1.0];
    const TECHNO: [f32; 6] = [0.0, 1.0, 0.1, 0.9, 1.0, 0.0];

    fn labeled() -> Vec<Labeled> {
        (0..12)
            .flat_map(|i| {
                [
                    Labeled {
                        vector: around(&HOUSE, i),
                        bpm: Some(124.0),
                        genre: 0,
                        tag: i64::try_from(i).unwrap() * 2,
                    },
                    Labeled {
                        vector: around(&TECHNO, i),
                        bpm: Some(132.0),
                        genre: 1,
                        tag: i64::try_from(i).unwrap() * 2 + 1,
                    },
                ]
            })
            .collect()
    }

    fn fit(l: &[Labeled]) -> Option<Model> {
        let lib: Vec<&[f32]> = l.iter().map(|x| x.vector.as_slice()).collect();
        Model::fit(l, &lib)
    }

    #[test]
    fn suggests_the_genre_of_the_closest_tracks() {
        let m = fit(&labeled()).unwrap();
        assert_eq!(m.size(), 24);
        let g = m.guess(&around(&TECHNO, 40), Some(131.0)).unwrap();
        assert_eq!(g.genre, 1);
        assert!(g.confidence > 0.6, "{g:?}");
        let g = m.guess(&around(&HOUSE, 41), None).unwrap();
        assert_eq!(g.genre, 0);
        assert!(m.self_check(100) > 0.9);
    }

    #[test]
    fn ambiguous_track_gets_low_confidence_and_alternatives() {
        let m = fit(&labeled()).unwrap();
        let mid: Vec<f32> = HOUSE
            .iter()
            .zip(&TECHNO)
            .map(|(a, b)| (a + b) / 2.0)
            .collect();
        let g = m.guess(&mid, Some(128.0)).unwrap();
        assert!(g.confidence < 0.7, "{g:?}");
        assert_eq!(g.alternatives.len(), 1);
    }

    #[test]
    fn neighbors_explain_the_guess_and_confusions_pair_genres() {
        let m = fit(&labeled()).unwrap();
        let n = m.neighbors(&around(&TECHNO, 40), Some(131.0), 3);
        assert_eq!(n.len(), 3);
        assert!(
            n.iter().all(|(tag, genre, _)| *genre == 1 && tag % 2 == 1),
            "{n:?}"
        );
        assert!(n[0].2 >= n[2].2);
        assert_eq!(m.neighbors(&[1.0], None, 3).len(), 0);
        // Separados, os gêneros não se confundem; misturando o gênero de algumas faixas, sim.
        assert_eq!(m.confusions(100).len(), 0);
        let mut mixed = labeled();
        for l in mixed.iter_mut().filter(|l| l.genre == 1).take(6) {
            l.genre = 0;
        }
        mixed.extend(labeled().into_iter().filter(|l| l.genre == 1).take(4));
        let m = fit(&mixed).unwrap();
        let pairs = m.confusions(100);
        assert_eq!(pairs.first().map(|p| (p.0, p.1)), Some((0, 1)), "{pairs:?}");
    }

    #[test]
    fn accuracy_is_measured_per_genre() {
        let m = fit(&labeled()).unwrap();
        let by = m.accuracy_by_genre(100);
        assert_eq!(by.len(), 2);
        assert!(
            by.iter().all(|&(tried, hits)| tried == 12 && hits == 12),
            "{by:?}"
        );
        // Um gênero cujas faixas parecem outro erra bastante mais que o vizinho.
        let mut mixed = labeled();
        for l in mixed.iter_mut().filter(|l| l.genre == 1).take(6) {
            l.genre = 0;
        }
        let by = fit(&mixed).unwrap().accuracy_by_genre(100);
        assert!(by[1].1 < by[1].0, "{by:?}");
        // O limite por gênero vale.
        assert!(m.accuracy_by_genre(4)[0].0 <= 6);
    }

    #[test]
    fn accuracy_by_group_forgives_mixing_styles_of_one_family() {
        // Dois "estilos" (0 e 1) de uma mesma família com timbres misturados, e um gênero à parte (2).
        let mut l = labeled();
        for x in &mut l {
            x.genre = if x.genre == 0 { 0 } else { 2 };
        }
        for (i, x) in l.iter_mut().filter(|x| x.genre == 0).enumerate() {
            x.genre = i % 2; // metade das "House" vira o estilo 1
        }
        let m = fit(&l).unwrap();
        let flat = m.accuracy_by_genre(100);
        let grouped = m.accuracy_by_group(100, &[0, 0, 1]);
        // Entre os estilos 0 e 1 o modelo se confunde; juntos, na família 0, ele acerta tudo.
        assert!(flat[0].1 < flat[0].0, "{flat:?}");
        assert_eq!(grouped[0], (12, 12), "{grouped:?}");
        assert_eq!(grouped[1], (12, 12));
        // Os votos por família ficam em `ranked`.
        let g = m.guess(&around(&HOUSE, 50), Some(124.0)).unwrap();
        assert_eq!(g.ranked[0].0, g.genre);
        assert!(g.ranked.len() >= 2);
    }

    #[test]
    fn needs_two_genres_with_enough_tracks() {
        let mut l = labeled();
        l.retain(|x| x.genre == 0);
        assert!(fit(&l).is_none());
        // Um gênero com só 2 faixas não conta.
        l.extend(labeled().into_iter().filter(|x| x.genre == 1).take(2));
        assert!(fit(&l).is_none());
        assert!(fit(&[]).is_none());
    }
}
