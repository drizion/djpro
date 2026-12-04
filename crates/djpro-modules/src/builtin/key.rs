//! Módulo de tom (spec §13.3): sugere o tom em notação Camelot (`8A`) a partir do áudio.

use djpro_analysis::key::{KEY_VERSION, analyze};

use crate::{Cost, Error, Field, Input, Manifest, Module, Suggestion, TrackView, Trigger, Value};

/// Identificador estável: vai para o banco e para o histórico (`module:key`).
pub const ID: &str = "key";

#[derive(Debug, Default, Clone)]
pub struct KeyModule;

const MANIFEST: Manifest = Manifest {
    id: ID,
    version: KEY_VERSION,
    produces: &[Field::Key],
    requires: &[Input::PcmMono22k],
    cost: Cost::Medium,
    triggers: &[Trigger::OnDemand, Trigger::OnGarimpoOpen],
    online: false,
};

impl Module for KeyModule {
    fn manifest(&self) -> &Manifest {
        &MANIFEST
    }

    fn analyze(&self, track: &TrackView<'_>) -> Result<Vec<Suggestion>, Error> {
        let pcm = track.pcm_mono.ok_or(Error::MissingInput {
            module: ID,
            input: Input::PcmMono22k,
        })?;
        let r = analyze(pcm, track.sample_rate).map_err(|e| Error::Other(e.to_string()))?;
        let chroma: Vec<String> = r.chroma.iter().map(|c| format!("{c:.4}")).collect();
        Ok(vec![Suggestion {
            field: Field::Key,
            value: Value::Text(r.key.to_string()),
            confidence: r.confidence,
            alternatives: r
                .alternatives
                .iter()
                .map(|(k, c)| (Value::Text(k.to_string()), *c))
                .collect(),
            details: Some(format!("{{\"chroma\":[{}]}}", chroma.join(","))),
        }])
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn requires_pcm() {
        let r = KeyModule.analyze(&TrackView::default());
        assert!(matches!(r, Err(Error::MissingInput { .. })));
    }
}
