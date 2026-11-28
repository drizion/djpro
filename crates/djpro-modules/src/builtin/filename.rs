//! Módulo de exemplo: extrai artista, título e versão do nome do arquivo (spec §10.4).
//!
//! Usa os padrões comuns de [`pattern`] (`Artista - Título (Versão)` e variações).
//! Serve de referência de como um módulo é escrito e testado.

use super::pattern::{self, Token};
use crate::{Cost, Error, Field, Input, Manifest, Module, Suggestion, TrackView, Trigger, Value};

#[derive(Debug, Default, Clone, Copy)]
pub struct FilenameParser;

const MANIFEST: Manifest = Manifest {
    id: "filename_parser",
    version: "0.2.0",
    produces: &[
        Field::Artist,
        Field::Title,
        Field::Version,
        Field::Bpm,
        Field::Key,
    ],
    requires: &[Input::Tags],
    cost: Cost::Light,
    triggers: &[Trigger::OnImport, Trigger::OnDemand],
    online: false,
};

impl Module for FilenameParser {
    fn manifest(&self) -> &Manifest {
        &MANIFEST
    }

    fn analyze(&self, track: &TrackView<'_>) -> Result<Vec<Suggestion>, Error> {
        let Some((_, caps)) = pattern::detect(pattern::stem(track.file_name)) else {
            return Ok(Vec::new());
        };
        // Confiança menor quando a tag já existe: a sugestão só aparece, não sobrescreve.
        let confidence = if track.title.is_some() || track.artist.is_some() {
            0.6
        } else {
            0.85
        };
        Ok(caps
            .into_iter()
            .filter_map(|(token, text)| {
                let (field, value) = match token {
                    Token::Artist => (Field::Artist, Value::Text(text)),
                    Token::Title => (Field::Title, Value::Text(text)),
                    Token::Version => (Field::Version, Value::Text(text)),
                    Token::Key => (Field::Key, Value::Text(text)),
                    Token::Bpm => (
                        Field::Bpm,
                        Value::Number(text.replace(',', ".").parse().ok()?),
                    ),
                    Token::Track => return None,
                };
                Some(Suggestion {
                    field,
                    value,
                    confidence,
                    alternatives: Vec::new(),
                    details: None,
                })
            })
            .collect())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn run(name: &str) -> Vec<(Field, String)> {
        let view = TrackView {
            file_name: name,
            ..Default::default()
        };
        FilenameParser
            .analyze(&view)
            .unwrap()
            .into_iter()
            .map(|s| match s.value {
                Value::Text(t) => (s.field, t),
                Value::Number(n) => (s.field, n.to_string()),
            })
            .collect()
    }

    #[test]
    fn artist_title_version() {
        assert_eq!(
            run("Fisher - Losing It (Extended Mix).wav"),
            vec![
                (Field::Artist, "Fisher".into()),
                (Field::Title, "Losing It".into()),
                (Field::Version, "Extended Mix".into()),
            ]
        );
    }

    #[test]
    fn without_version() {
        assert_eq!(run("Mochakk - Jealous.mp3").len(), 2);
    }

    #[test]
    fn unknown_pattern_suggests_nothing() {
        assert_eq!(run("faixa_01.wav"), Vec::new());
    }
}
