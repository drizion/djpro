//! Padrões de nome de arquivo (spec §10.4): `{artist} - {title} ({version})`.
//!
//! Um padrão é uma sequência de **campos** entre chaves e **textos fixos**. O casamento
//! tenta, com retrocesso, todas as posições dos textos fixos; um campo nunca contém o texto
//! fixo que vem logo depois dele, o que resolve nomes como `Título (feat. X) (Extended Mix)`.

use std::fmt;

/// O que um campo do padrão captura.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Token {
    Artist,
    Title,
    Version,
    Bpm,
    Key,
    /// Número da faixa no álbum; é lido mas não vira metadado.
    Track,
}

impl Token {
    pub const ALL: [Self; 6] = [
        Self::Artist,
        Self::Title,
        Self::Version,
        Self::Bpm,
        Self::Key,
        Self::Track,
    ];

    /// Nome usado dentro das chaves do padrão (`{artist}`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Title => "title",
            Self::Version => "version",
            Self::Bpm => "bpm",
            Self::Key => "key",
            Self::Track => "track",
        }
    }

    #[must_use]
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == s)
    }

    /// Valida o conteúdo capturado: BPM, tom e número da faixa têm formato próprio.
    fn accepts(self, v: &str) -> bool {
        match self {
            Self::Bpm => v
                .replace(',', ".")
                .parse::<f64>()
                .is_ok_and(|n| (40.0..=300.0).contains(&n)),
            Self::Key => is_key(v),
            Self::Track => v.len() <= 3 && v.chars().all(|c| c.is_ascii_digit()),
            Self::Artist | Self::Title | Self::Version => true,
        }
    }
}

/// Tom no formato Camelot (`8A`, `12B`) ou musical (`Am`, `F#m`, `Bb`).
fn is_key(v: &str) -> bool {
    let b = v.as_bytes();
    let camelot = (1..=2).contains(&(b.len() - 1.min(b.len())))
        && b.last()
            .is_some_and(|c| matches!(c, b'A' | b'B' | b'a' | b'b'))
        && v[..v.len() - 1]
            .parse::<u8>()
            .is_ok_and(|n| (1..=12).contains(&n));
    let mut chars = v.chars();
    let musical = chars.next().is_some_and(|c| ('A'..='G').contains(&c))
        && matches!(chars.as_str(), "" | "m" | "#" | "b" | "#m" | "bm");
    camelot || musical
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Lit(String),
    Field(Token),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatternError {
    #[error("campo desconhecido: {0}")]
    UnknownField(String),
    #[error("chave sem fechar no padrão")]
    Unclosed,
    #[error("dois campos seguidos precisam de um texto entre eles")]
    AdjacentFields,
    #[error("o padrão não tem nenhum campo")]
    NoFields,
}

/// Padrão compilado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    source: String,
    parts: Vec<Part>,
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.source)
    }
}

impl Pattern {
    /// Compila `{artist} - {title} ({version})`.
    ///
    /// # Errors
    /// Campo desconhecido, chave aberta, campos colados ou padrão sem campos.
    pub fn parse(source: &str) -> Result<Self, PatternError> {
        let mut parts: Vec<Part> = Vec::new();
        let mut rest = source;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('{') {
                let (name, tail) = after.split_once('}').ok_or(PatternError::Unclosed)?;
                let token = Token::from_name(name.trim())
                    .ok_or_else(|| PatternError::UnknownField(name.to_owned()))?;
                if matches!(parts.last(), Some(Part::Field(_))) {
                    return Err(PatternError::AdjacentFields);
                }
                parts.push(Part::Field(token));
                rest = tail;
            } else {
                let end = rest.find('{').unwrap_or(rest.len());
                parts.push(Part::Lit(rest[..end].to_owned()));
                rest = &rest[end..];
            }
        }
        if !parts.iter().any(|p| matches!(p, Part::Field(_))) {
            return Err(PatternError::NoFields);
        }
        Ok(Self {
            source: source.to_owned(),
            parts,
        })
    }

    /// Casa o nome do arquivo (sem extensão) e devolve o que cada campo capturou.
    #[must_use]
    pub fn captures(&self, stem: &str) -> Option<Vec<(Token, String)>> {
        let mut out = Vec::new();
        match_parts(&self.parts, stem, &mut out).then_some(out)
    }
}

fn match_parts(parts: &[Part], text: &str, out: &mut Vec<(Token, String)>) -> bool {
    let Some((first, rest)) = parts.split_first() else {
        return text.is_empty();
    };
    match first {
        Part::Lit(l) => text
            .strip_prefix(l.as_str())
            .is_some_and(|t| match_parts(rest, t, out)),
        Part::Field(token) => match rest.first() {
            // Último elemento: o campo leva todo o resto.
            None => capture(*token, text, out),
            Some(Part::Lit(next)) => {
                for (at, _) in text.match_indices(next.as_str()) {
                    let value = &text[..at];
                    // O último campo não pode conter o texto fixo que o fecha (ex.: o `)` da versão);
                    // assim `Título (feat. X) (Mix)` fica com o último grupo como versão.
                    let closes = !rest[1..].iter().any(|p| matches!(p, Part::Field(_)));
                    if closes && value.contains(next.as_str()) {
                        break;
                    }
                    let mark = out.len();
                    if capture(*token, value, out)
                        && match_parts(&rest[1..], &text[at + next.len()..], out)
                    {
                        return true;
                    }
                    out.truncate(mark);
                }
                false
            }
            Some(Part::Field(_)) => false, // impedido na compilação
        },
    }
}

fn capture(token: Token, value: &str, out: &mut Vec<(Token, String)>) -> bool {
    let v = value.trim();
    if v.is_empty() || !token.accepts(v) {
        return false;
    }
    out.push((token, v.to_owned()));
    true
}

/// Padrões comuns, do mais específico para o mais genérico.
pub const COMMON_PATTERNS: &[&str] = &[
    "{track} - {artist} - {title} ({version})",
    "{track} - {artist} - {title}",
    "{artist} - {title} ({version})",
    "{artist} - {title} [{version}]",
    "{artist} - {title}",
    "{key} - {bpm} - {artist} - {title}",
    "{bpm} - {key} - {artist} - {title}",
];

/// Primeiro padrão comum que casa com o nome. Devolve o padrão e as capturas.
#[must_use]
pub fn detect(stem: &str) -> Option<(Pattern, Vec<(Token, String)>)> {
    COMMON_PATTERNS.iter().find_map(|src| {
        let p = Pattern::parse(src).ok()?;
        let caps = p.captures(stem)?;
        Some((p, caps))
    })
}

/// Nome do arquivo sem a extensão.
#[must_use]
pub fn stem(file_name: &str) -> &str {
    file_name.rsplit_once('.').map_or(file_name, |(s, _)| s)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn caps(pattern: &str, name: &str) -> Option<Vec<(Token, String)>> {
        Pattern::parse(pattern).unwrap().captures(name)
    }

    fn pairs(v: Vec<(Token, String)>) -> Vec<(&'static str, String)> {
        v.into_iter().map(|(t, s)| (t.name(), s)).collect()
    }

    #[test]
    fn simple_pattern() {
        let c = caps("{artist} - {title}", "Fisher - Losing It").unwrap();
        assert_eq!(
            pairs(c),
            vec![("artist", "Fisher".into()), ("title", "Losing It".into())]
        );
    }

    #[test]
    fn title_keeps_extra_separators() {
        let c = caps("{artist} - {title}", "A - B - C").unwrap();
        assert_eq!(pairs(c)[1].1, "B - C");
    }

    #[test]
    fn version_in_parentheses_takes_the_last_group() {
        let c = caps(
            "{artist} - {title} ({version})",
            "Fisher - Losing It (feat. X) (Extended Mix)",
        )
        .unwrap();
        assert_eq!(
            pairs(c),
            vec![
                ("artist", "Fisher".into()),
                ("title", "Losing It (feat. X)".into()),
                ("version", "Extended Mix".into()),
            ]
        );
    }

    #[test]
    fn literal_tail_must_match_exactly() {
        assert!(caps("{artist} - {title} ({version})", "Fisher - Losing It").is_none());
        assert!(
            caps(
                "{artist} - {title} ({version})",
                "Fisher - Losing It (Mix) extra"
            )
            .is_none()
        );
    }

    #[test]
    fn typed_fields_are_validated() {
        let c = caps("{key} - {bpm} - {title}", "8A - 125 - Losing It").unwrap();
        assert_eq!(pairs(c)[1], ("bpm", "125".into()));
        assert!(caps("{key} - {bpm} - {title}", "Fisher - Losing - It").is_none());
        assert!(caps("{bpm} - {title}", "999 - Losing It").is_none());
    }

    #[test]
    fn keys() {
        for ok in ["8A", "12B", "Am", "F#m", "Bb", "C"] {
            assert!(is_key(ok), "{ok}");
        }
        for bad in ["13A", "0A", "H", "Fisher", "", "A", "88A"] {
            // "A" sozinho é a nota Lá maior, então é válido.
            if bad != "A" {
                assert!(!is_key(bad), "{bad}");
            }
        }
    }

    #[test]
    fn detects_common_patterns_most_specific_first() {
        let (p, c) = detect("01 - Fisher - Losing It (Extended Mix)").unwrap();
        assert_eq!(p.to_string(), "{track} - {artist} - {title} ({version})");
        assert_eq!(c.len(), 4);

        let (p, _) = detect("Fisher - Losing It").unwrap();
        assert_eq!(p.to_string(), "{artist} - {title}");
        assert!(detect("faixa_01").is_none());
    }

    #[test]
    fn invalid_patterns_are_rejected() {
        assert_eq!(
            Pattern::parse("{artista} - {title}"),
            Err(PatternError::UnknownField("artista".into()))
        );
        assert_eq!(Pattern::parse("{artist"), Err(PatternError::Unclosed));
        assert_eq!(
            Pattern::parse("{artist}{title}"),
            Err(PatternError::AdjacentFields)
        );
        assert_eq!(Pattern::parse("só texto"), Err(PatternError::NoFields));
    }
}
