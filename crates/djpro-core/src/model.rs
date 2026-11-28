//! Tipos de domínio compartilhados por banco, módulos, integrações e UI.

use serde::{Deserialize, Serialize};

use crate::{Error, Result, ids::GenreId};

/// Nota de 0 a 5 estrelas. 0 = sem nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, type = "0 | 1 | 2 | 3 | 4 | 5")
)]
pub struct Rating(u8);

impl Rating {
    pub const MAX: u8 = 5;

    pub fn new(stars: u8) -> Result<Self> {
        if stars <= Self::MAX {
            Ok(Self(stars))
        } else {
            Err(Error::InvalidRating(stars))
        }
    }

    pub fn stars(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Rating {
    type Error = Error;
    fn try_from(v: u8) -> Result<Self> {
        Self::new(v)
    }
}

impl From<Rating> for u8 {
    fn from(r: Rating) -> Self {
        r.0
    }
}

/// Formatos de áudio reconhecidos pelo escaneamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum AudioFormat {
    Wav,
    Aiff,
    Flac,
    Mp3,
    M4a,
    Ogg,
}

impl AudioFormat {
    pub const ALL: [Self; 6] = [
        Self::Wav,
        Self::Aiff,
        Self::Flac,
        Self::Mp3,
        Self::M4a,
        Self::Ogg,
    ];

    /// Identifica o formato pela extensão (sem ponto, qualquer caixa).
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "wav" | "wave" => Some(Self::Wav),
            "aif" | "aiff" => Some(Self::Aiff),
            "flac" => Some(Self::Flac),
            "mp3" => Some(Self::Mp3),
            "m4a" | "aac" | "mp4" => Some(Self::M4a),
            "ogg" | "oga" => Some(Self::Ogg),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Aiff => "aiff",
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Ogg => "ogg",
        }
    }
}

/// Gênero musical cadastrado pelo DJ (spec §11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Genre {
    pub id: GenreId,
    pub name: String,
    pub parent: Option<GenreId>,
    /// Cor em hexadecimal `#RRGGBB`.
    pub color: String,
    pub favorite: bool,
    /// Posição na lista de favoritos (define a tecla 1–9 no Garimpo).
    pub sort_order: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rating_limits() {
        assert!(Rating::new(5).is_ok());
        assert!(matches!(Rating::new(6), Err(Error::InvalidRating(6))));
    }

    #[test]
    fn format_from_extension_ignores_case() {
        assert_eq!(AudioFormat::from_extension("WAV"), Some(AudioFormat::Wav));
        assert_eq!(AudioFormat::from_extension("aif"), Some(AudioFormat::Aiff));
        assert_eq!(AudioFormat::from_extension("txt"), None);
    }
}
