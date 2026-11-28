//! Tags: leitura e escrita por formato (lofty), mapeamento centralizado de campos
//! (nota → POPM, BPM → TBPM, tom → TKEY, gênero → TCON...) e backup das tags originais
//! antes da primeira gravação (spec §10.6).
//!
//! Status: leitura implementada; escrita na próxima etapa.

use std::path::Path;

use lofty::{
    file::{AudioFile, TaggedFileExt},
    prelude::{Accessor, ItemKey},
    tag::Tag,
};

/// Erros de tags.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("não foi possível ler {path}: {source}")]
    Read {
        path: String,
        source: lofty::error::FileParseError,
    },
}

/// Propriedades técnicas do áudio.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioProps {
    pub duration_ms: u64,
    /// kbps
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
}

/// Metadados lidos das tags. Tudo opcional: arquivo sem tag é normal.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagData {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<i32>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub has_artwork: bool,
}

/// Resultado da leitura de um arquivo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileInfo {
    pub props: AudioProps,
    pub tags: TagData,
}

/// Lê propriedades e tags. Só lê o cabeçalho e as tags, nunca o áudio inteiro.
pub fn read(path: &Path) -> Result<FileInfo, Error> {
    let tagged = lofty::read_from_path(path).map_err(|source| Error::Read {
        path: path.display().to_string(),
        source,
    })?;
    let p = tagged.properties();
    let props = AudioProps {
        duration_ms: u64::try_from(p.duration().as_millis()).unwrap_or(u64::MAX),
        bitrate: p.audio_bitrate(),
        sample_rate: p.sample_rate(),
        bit_depth: p.bit_depth(),
        channels: p.channels(),
    };
    let tags = tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())
        .map(tag_data)
        .unwrap_or_default();
    Ok(FileInfo { props, tags })
}

fn tag_data(tag: &Tag) -> TagData {
    let text = |s: Option<std::borrow::Cow<'_, str>>| {
        s.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
    };
    TagData {
        title: text(tag.title()),
        artist: text(tag.artist()),
        album: text(tag.album()),
        genre: text(tag.genre()),
        comment: text(tag.comment()),
        year: tag
            .get_string(ItemKey::Year)
            .or_else(|| tag.get_string(ItemKey::RecordingDate))
            .and_then(parse_year),
        bpm: tag
            .get_string(ItemKey::Bpm)
            .or_else(|| tag.get_string(ItemKey::IntegerBpm))
            .and_then(parse_bpm),
        key: tag
            .get_string(ItemKey::InitialKey)
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_owned),
        has_artwork: !tag.pictures().is_empty(),
    }
}

/// "2019", "2019-05-03" → 2019.
fn parse_year(s: &str) -> Option<i32> {
    s.trim()
        .get(..4)?
        .parse()
        .ok()
        .filter(|y| (1900..=2100).contains(y))
}

/// Aceita "125", "125.00", "125,5". Valores fora de 40–300 são descartados.
fn parse_bpm(s: &str) -> Option<f64> {
    let v: f64 = s.trim().replace(',', ".").parse().ok()?;
    (40.0..=300.0).contains(&v).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_parsing() {
        assert_eq!(parse_year("2019-05-03"), Some(2019));
        assert_eq!(parse_year("19"), None);
        assert_eq!(parse_year("0000"), None);
    }

    #[test]
    fn bpm_parsing() {
        assert_eq!(parse_bpm("125,5"), Some(125.5));
        assert_eq!(parse_bpm(" 128 "), Some(128.0));
        assert_eq!(parse_bpm("0"), None);
    }
}
