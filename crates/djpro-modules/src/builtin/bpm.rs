//! Módulo de BPM (spec §13.3): sugere o andamento a partir do áudio.
//!
//! A faixa de BPM aceita (padrão 75–165) é o que decide entre meio e dobro; gêneros rápidos,
//! como drum & bass, pedem uma faixa própria (160–180).

use djpro_analysis::bpm::{BPM_VERSION, BpmConfig, analyze_with};

use crate::{Cost, Error, Field, Input, Manifest, Module, Suggestion, TrackView, Trigger, Value};

/// Identificador estável: vai para o banco e para o histórico (`module:bpm`).
pub const ID: &str = "bpm";

#[derive(Debug, Default, Clone)]
pub struct BpmModule {
    pub config: BpmConfig,
    /// Andamentos já recusados: a análise procura um diferente deles (até 3% de distância).
    pub exclude: Vec<f64>,
    /// BPMs favoritos do DJ: ajudam a decidir entre candidatos parecidos.
    pub favorites: Vec<f64>,
}

const MANIFEST: Manifest = Manifest {
    id: ID,
    version: BPM_VERSION,
    produces: &[Field::Bpm],
    requires: &[Input::PcmMono22k],
    cost: Cost::Medium,
    triggers: &[Trigger::OnDemand, Trigger::OnGarimpoOpen],
    online: false,
};

impl Module for BpmModule {
    fn manifest(&self) -> &Manifest {
        &MANIFEST
    }

    fn analyze(&self, track: &TrackView<'_>) -> Result<Vec<Suggestion>, Error> {
        let pcm = track.pcm_mono.ok_or(Error::MissingInput {
            module: ID,
            input: Input::PcmMono22k,
        })?;
        let r = analyze_with(
            pcm,
            track.sample_rate,
            &self.config,
            &self.exclude,
            &self.favorites,
        )
        .map_err(|e| Error::Other(e.to_string()))?;
        Ok(vec![Suggestion {
            field: Field::Bpm,
            value: Value::Number(r.bpm),
            confidence: r.confidence,
            // Meio e dobro ficam como alternativas, para o DJ corrigir a oitava com um clique.
            alternatives: {
                // Outros andamentos plausíveis primeiro; depois meio e dobro, sem repetir.
                let octaves = [r.bpm / 2.0, r.bpm * 2.0]
                    .into_iter()
                    .filter(|b| (40.0..=300.0).contains(b))
                    .map(|b| ((b * 100.0).round() / 100.0, r.confidence * 0.5));
                let mut all: Vec<(f64, f32)> = r.alternatives.clone();
                for (b, c) in octaves {
                    if !all.iter().any(|&(o, _)| (o - b).abs() <= b * 0.03) {
                        all.push((b, c));
                    }
                }
                all.sort_by(|a, b| b.1.total_cmp(&a.1));
                all.into_iter()
                    .map(|(b, c)| (Value::Number(b), c))
                    .collect()
            },
            details: Some(match r.phrase_start_ms {
                Some(p) => format!(
                    "{{\"first_beat_ms\":{:.1},\"phrase_start_ms\":{p:.1}}}",
                    r.first_beat_ms
                ),
                None => format!("{{\"first_beat_ms\":{:.1}}}", r.first_beat_ms),
            }),
        }])
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_precision_loss)]
mod tests {
    use super::*;

    #[test]
    fn requires_pcm() {
        let r = BpmModule::default().analyze(&TrackView::default());
        assert!(matches!(r, Err(Error::MissingInput { .. })));
    }

    #[test]
    fn suggests_bpm_with_octave_alternatives() {
        // Pulso de 120 BPM em 22,05 kHz.
        let rate = 22_050u32;
        let period = rate as usize / 2;
        let pcm: Vec<f32> = (0..rate as usize * 20)
            .map(|i| {
                let p = i % period;
                if p < 1500 {
                    (p as f32 * 0.05).sin() * (-(p as f32) / 400.0).exp()
                } else {
                    0.0
                }
            })
            .collect();
        let view = TrackView {
            pcm_mono: Some(&pcm),
            sample_rate: rate,
            ..Default::default()
        };
        let s = BpmModule::default().analyze(&view).unwrap();
        assert_eq!(s.len(), 1);
        let Value::Number(bpm) = s[0].value else {
            panic!("esperava número")
        };
        assert!((bpm - 120.0).abs() < 1.0, "{bpm}");
        assert!(
            s[0].alternatives.len() >= 2,
            "meio e dobro ficam como alternativas"
        );
    }
}
