//! Módulo de exemplo: extrai artista, título e versão do nome do arquivo (spec §10.4).
//!
//! Padrão suportado nesta primeira versão: `Artista - Título (Versão).ext`.
//! Serve de referência de como um módulo é escrito e testado.

use crate::{Cost, Error, Field, Input, Manifest, Module, Suggestion, TrackView, Trigger, Value};

#[derive(Debug, Default, Clone, Copy)]
pub struct FilenameParser;

const MANIFEST: Manifest = Manifest {
    id: "filename_parser",
    version: "0.1.0",
    produces: &[Field::Artist, Field::Title, Field::Version],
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
        let stem = track
            .file_name
            .rsplit_once('.')
            .map_or(track.file_name, |(s, _)| s);
        let Some((artist, rest)) = stem.split_once(" - ") else {
            return Ok(Vec::new());
        };
        let (title, version) = match rest.rsplit_once(" (") {
            Some((t, v)) if v.ends_with(')') => (t, Some(&v[..v.len() - 1])),
            _ => (rest, None),
        };
        let mut out = Vec::with_capacity(3);
        let mut push = |field, text: &str, confidence| {
            let text = text.trim();
            if !text.is_empty() {
                out.push(Suggestion {
                    field,
                    value: Value::Text(text.to_owned()),
                    confidence,
                    alternatives: Vec::new(),
                });
            }
        };
        // Confiança menor quando a tag já existe: a sugestão só aparece, não sobrescreve.
        let c = if track.title.is_some() || track.artist.is_some() {
            0.6
        } else {
            0.85
        };
        push(Field::Artist, artist, c);
        push(Field::Title, title, c);
        if let Some(v) = version {
            push(Field::Version, v, c);
        }
        Ok(out)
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
