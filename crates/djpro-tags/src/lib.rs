//! Tags: leitura e escrita por formato (lofty), mapeamento centralizado de campos
//! (nota → POPM, BPM → TBPM, tom → TKEY, gênero → TCON...) e instantâneo das tags originais
//! para backup antes da primeira gravação (spec §10.6). Capa em [`artwork`] (spec §10.5).

pub mod artwork;

use std::{
    borrow::Cow,
    path::{Path, PathBuf},
};

use lofty::{
    config::WriteOptions,
    file::{AudioFile, FileType, TaggedFile, TaggedFileExt},
    prelude::{Accessor, ItemKey},
    probe::Probe,
    tag::{
        Tag, TagType,
        items::popularimeter::{Popularimeter, StarRating},
    },
};
use serde::{Deserialize, Serialize};

/// Erros de tags.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("não foi possível ler {path}: {source}")]
    Read {
        path: String,
        source: lofty::error::FileParseError,
    },
    #[error("não foi possível gravar {path}: {source}")]
    Write {
        path: String,
        source: lofty::error::FileEncodingError,
    },
    #[error("erro de E/S em {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("este formato não aceita tags")]
    NoTag,
    #[error("imagem inválida: {0}")]
    Image(String),
}

impl Error {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Read { .. } => "decode",
            Self::Write { .. } | Self::NoTag => "tag-write",
            Self::Io { .. } => "io",
            Self::Image(_) => "image",
        }
    }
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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TagData {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Subtítulo da faixa (ex.: "Extended Mix").
    pub version: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<i32>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    /// Nota em estrelas (1–5). `None` = sem nota.
    pub rating: Option<u8>,
    pub has_artwork: bool,
    /// Hash da capa que estava no arquivo, guardada no cache da área (só no instantâneo de
    /// backup; preenchido por quem grava, para poder restaurar a imagem original).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_hash: Option<String>,
}

/// Resultado da leitura de um arquivo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileInfo {
    pub props: AudioProps,
    pub tags: TagData,
}

/// Tipo de tag preferido por formato. WAV e AIFF usam `ID3v2` (é o que Rekordbox, Serato e
/// CDJs leem); o `RIFF INFO` não guarda BPM, tom nem nota.
pub(crate) fn preferred_type(file: &TaggedFile) -> TagType {
    match file.file_type() {
        FileType::Wav | FileType::Aiff => TagType::Id3v2,
        _ => file.primary_tag_type(),
    }
}

/// Lê propriedades e tags. Só lê o cabeçalho e as tags, nunca o áudio inteiro.
///
/// # Errors
/// Arquivo ilegível ou em formato desconhecido.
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
        .tag(preferred_type(&tagged))
        .or_else(|| tagged.primary_tag())
        .or_else(|| tagged.first_tag())
        .map(tag_data)
        .unwrap_or_default();
    Ok(FileInfo { props, tags })
}

fn tag_data(tag: &Tag) -> TagData {
    let text = |s: Option<Cow<'_, str>>| s.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let item = |k: ItemKey| {
        tag.get_string(k)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    TagData {
        title: text(tag.title()),
        artist: text(tag.artist()),
        album: text(tag.album()),
        version: item(ItemKey::TrackSubtitle),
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
        key: item(ItemKey::InitialKey),
        rating: tag.ratings().next().map(|r| r.rating() as u8),
        has_artwork: !tag.pictures().is_empty(),
        artwork_hash: None,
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

/// Como o BPM vai para a tag: sem zeros à direita ("125", "125.5").
fn format_bpm(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// O que deve ficar nas tags do arquivo. Campo `None` **remove** o valor da tag; o chamador
/// monta o estado completo a partir do banco (que reflete o arquivo + as edições).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagWrite {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub version: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<i32>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    /// Estrelas, 0 = sem nota.
    pub rating: u8,
    /// Capa: manter, trocar ou remover.
    pub artwork: artwork::ArtworkWrite,
}

impl From<&TagData> for TagWrite {
    /// Usado para restaurar as tags originais a partir do instantâneo.
    fn from(d: &TagData) -> Self {
        Self {
            title: d.title.clone(),
            artist: d.artist.clone(),
            album: d.album.clone(),
            version: d.version.clone(),
            genre: d.genre.clone(),
            comment: d.comment.clone(),
            year: d.year,
            bpm: d.bpm,
            key: d.key.clone(),
            rating: d.rating.unwrap_or(0),
            artwork: artwork::ArtworkWrite::Keep,
        }
    }
}

fn set_text(tag: &mut Tag, key: ItemKey, value: Option<&str>) {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => {
            tag.insert_text(key, v.to_owned());
        }
        None => tag.remove_key(key),
    }
}

fn apply(tag: &mut Tag, w: &TagWrite) {
    set_text(tag, ItemKey::TrackTitle, w.title.as_deref());
    set_text(tag, ItemKey::TrackArtist, w.artist.as_deref());
    set_text(tag, ItemKey::AlbumTitle, w.album.as_deref());
    set_text(tag, ItemKey::TrackSubtitle, w.version.as_deref());
    set_text(tag, ItemKey::Genre, w.genre.as_deref());
    set_text(tag, ItemKey::Comment, w.comment.as_deref());
    set_text(tag, ItemKey::InitialKey, w.key.as_deref());
    // Cada formato guarda o ano em uma chave diferente; as que não existem são ignoradas.
    let year = w.year.map(|y| y.to_string());
    set_text(tag, ItemKey::Year, year.as_deref());
    set_text(tag, ItemKey::RecordingDate, year.as_deref());
    // ID3v2 só aceita BPM inteiro (`TBPM`); Vorbis e MP4 guardam o decimal. Gravamos os dois
    // e as chaves que o formato não suporta são ignoradas.
    set_text(tag, ItemKey::Bpm, w.bpm.map(format_bpm).as_deref());
    set_text(
        tag,
        ItemKey::IntegerBpm,
        w.bpm.map(|b| format!("{}", b.round())).as_deref(),
    );

    // Só mexe na nota se ela mudou: preserva as notas e contadores de outros programas.
    let current = tag.ratings().next().map_or(0, |r| r.rating() as u8);
    if current != w.rating {
        tag.remove_key(ItemKey::Popularimeter);
        if let Some(stars) = star(w.rating) {
            // Convenção do Windows Media Player (1/64/128/196/255), a mais lida por DJs.
            tag.insert_text(
                ItemKey::Popularimeter,
                Popularimeter::windows_media_player(stars, 0).to_string(),
            );
        }
    }
}

fn star(n: u8) -> Option<StarRating> {
    Some(match n {
        1 => StarRating::One,
        2 => StarRating::Two,
        3 => StarRating::Three,
        4 => StarRating::Four,
        5 => StarRating::Five,
        _ => return None,
    })
}

/// Grava `w` nas tags do arquivo. Devolve `false` (sem tocar no arquivo) se ele já estava
/// igual. A gravação é segura: o arquivo é copiado, as tags são escritas na cópia e a cópia
/// substitui o original, então uma falha no meio nunca deixa o arquivo pela metade.
///
/// # Errors
/// Arquivo ilegível, somente leitura ou em formato sem suporte a tags.
pub fn write(path: &Path, w: &TagWrite) -> Result<bool, Error> {
    write_with(path, w, WriteOptions::default())
}

/// Como [`write`], mas em ID3v2.3 (a versão que CDJs e XDJ antigos leem). Só afeta formatos
/// que usam ID3.
///
/// # Errors
/// Os mesmos de [`write`].
pub fn write_id3v23(path: &Path, w: &TagWrite) -> Result<bool, Error> {
    write_with(path, w, WriteOptions::new().use_id3v23(true))
}

fn write_with(path: &Path, w: &TagWrite, options: WriteOptions) -> Result<bool, Error> {
    load(path)?.write_with(w, options)
}

/// Arquivos maiores que isto não vão inteiros para a memória: a gravação usa uma cópia em
/// disco, como antes.
const MAX_IN_MEMORY: u64 = 256 * 1024 * 1024;

/// Um arquivo lido **uma vez** (spec §13.5): as tags originais para o backup e o conteúdo na
/// memória para a gravação, sem voltar ao disco para ler de novo.
pub struct Loaded {
    path: PathBuf,
    /// O arquivo inteiro; `None` se grande demais para a memória.
    bytes: Option<Vec<u8>>,
    tagged: TaggedFile,
    original: TagData,
}

/// Lê o arquivo (inteiro, se couber na memória) e as tags que ele tem hoje.
///
/// # Errors
/// Arquivo ilegível ou em formato desconhecido.
pub fn load(path: &Path) -> Result<Loaded, Error> {
    load_limited(path, MAX_IN_MEMORY)
}

fn load_limited(path: &Path, max_in_memory: u64) -> Result<Loaded, Error> {
    let name = path.display().to_string();
    let io = |source| Error::Io {
        path: name.clone(),
        source,
    };
    let read_err = |source| Error::Read {
        path: name.clone(),
        source,
    };
    let big = std::fs::metadata(path).map_err(io)?.len() > max_in_memory;
    let (bytes, tagged) = if big {
        (None, lofty::read_from_path(path).map_err(read_err)?)
    } else {
        let bytes = std::fs::read(path).map_err(io)?;
        let mut probe = Probe::new(std::io::Cursor::new(bytes.as_slice()));
        probe = match FileType::from_path(path) {
            Some(t) => probe.set_file_type(t),
            None => probe.guess_file_type().map_err(|e| read_err(e.into()))?,
        };
        let tagged = probe.read().map_err(read_err)?;
        (Some(bytes), tagged)
    };
    let original = tagged
        .tag(preferred_type(&tagged))
        .or_else(|| tagged.primary_tag())
        .or_else(|| tagged.first_tag())
        .map(tag_data)
        .unwrap_or_default();
    Ok(Loaded {
        path: path.to_owned(),
        bytes,
        tagged,
        original,
    })
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Loaded")
            .field("path", &self.path)
            .field("in_memory", &self.bytes.is_some())
            .finish_non_exhaustive()
    }
}

impl Loaded {
    /// As tags que o arquivo tinha ao ser lido (o que o backup guarda).
    #[must_use]
    pub fn original(&self) -> &TagData {
        &self.original
    }

    /// Grava `w`. Devolve `false` (sem tocar no arquivo) se nada mudaria.
    ///
    /// # Errors
    /// Os mesmos de [`write`].
    pub fn write(self, w: &TagWrite) -> Result<bool, Error> {
        self.write_with(w, WriteOptions::default())
    }

    fn write_with(mut self, w: &TagWrite, options: WriteOptions) -> Result<bool, Error> {
        let name = self.path.display().to_string();
        let kind = preferred_type(&self.tagged);
        if self.tagged.tag(kind).is_none() {
            self.tagged.insert_tag(Tag::new(kind));
        }
        let tag = self.tagged.tag_mut(kind).ok_or(Error::NoTag)?;
        let before = tag_data(tag);
        apply(tag, w);
        let artwork_changed = artwork::apply(tag, &w.artwork);
        if !artwork_changed && tag_data(tag) == before {
            return Ok(false);
        }

        let tmp = temp_path(&self.path);
        let io = |source| Error::Io {
            path: name.clone(),
            source,
        };
        let saved = match self.bytes {
            // Lido uma vez: a tag é aplicada na memória e o resultado vai ao disco uma vez.
            Some(bytes) => {
                let mut cursor = std::io::Cursor::new(bytes);
                self.tagged
                    .save_to(&mut cursor, options)
                    .map_err(|source| Error::Write {
                        path: name.clone(),
                        source,
                    })
                    .and_then(|()| std::fs::write(&tmp, cursor.into_inner()).map_err(io))
            }
            // Grande demais para a memória: copia em disco e grava na cópia.
            None => std::fs::copy(&self.path, &tmp).map_err(io).and_then(|_| {
                self.tagged
                    .save_to_path(&tmp, options)
                    .map_err(|source| Error::Write {
                        path: name.clone(),
                        source,
                    })
            }),
        };
        if let Err(e) = saved {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&tmp, &self.path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(io(e));
        }
        Ok(true)
    }
}

fn temp_path(path: &Path) -> PathBuf {
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned());
    path.with_file_name(format!(".{}.djpro-tmp", file.unwrap_or_default()))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]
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

    #[test]
    fn bpm_formatting() {
        assert_eq!(format_bpm(125.0), "125");
        assert_eq!(format_bpm(125.5), "125.5");
        assert_eq!(format_bpm(124.98), "124.98");
    }

    /// WAV PCM 16 bits mono mínimo (0,1 s de silêncio).
    fn wav(dir: &Path, name: &str) -> PathBuf {
        let data = vec![0u8; 8820];
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&44_100u32.to_le_bytes());
        w.extend_from_slice(&88_200u32.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        let p = dir.join(name);
        std::fs::write(&p, w).unwrap();
        p
    }

    /// WAV PCM estéreo de `depth` bits, 44,1 kHz, 0,1 s de silêncio.
    fn wav_depth(dir: &Path, depth: u16) -> PathBuf {
        let bytes = u32::from(depth / 8);
        let data = vec![0u8; (4410 * 2 * bytes) as usize];
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&44_100u32.to_le_bytes());
        w.extend_from_slice(&(44_100 * 2 * bytes).to_le_bytes());
        w.extend_from_slice(&((2 * bytes) as u16).to_le_bytes());
        w.extend_from_slice(&depth.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        let p = dir.join(format!("w{depth}.wav"));
        std::fs::write(&p, w).unwrap();
        p
    }

    #[test]
    fn le_profundidade_de_wav_16_e_24_bits() {
        let dir = tempfile::tempdir().unwrap();
        for depth in [16u16, 24] {
            let props = read(&wav_depth(dir.path(), depth)).unwrap().props;
            assert_eq!(props.bit_depth, Some(depth as u8));
            assert_eq!(props.channels, Some(2));
            assert_eq!(props.sample_rate, Some(44_100));
        }
    }

    #[test]
    fn le_profundidade_de_flac() {
        // "fLaC" + bloco STREAMINFO (último, 34 bytes): 44,1 kHz, 2 canais, 24 bits, 44100 amostras.
        let mut f = b"fLaC".to_vec();
        f.extend_from_slice(&[0x80, 0, 0, 34]);
        f.extend_from_slice(&4096u16.to_be_bytes());
        f.extend_from_slice(&4096u16.to_be_bytes());
        f.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        // taxa (20 bits) | canais-1 (3) | bits-1 (5) | amostras (36)
        let packed: u64 = (44_100u64 << 44) | (1u64 << 41) | (23u64 << 36) | 0xac44;
        f.extend_from_slice(&packed.to_be_bytes());
        f.extend_from_slice(&[0u8; 16]);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.flac");
        std::fs::write(&p, f).unwrap();
        let props = read(&p).unwrap().props;
        assert_eq!(props.bit_depth, Some(24));
        assert_eq!(props.channels, Some(2));
    }

    fn full() -> TagWrite {
        TagWrite {
            title: Some("Losing It".into()),
            artist: Some("Fisher".into()),
            album: Some("Single".into()),
            version: Some("Extended Mix".into()),
            genre: Some("Tech House".into()),
            comment: Some("peak time".into()),
            year: Some(2018),
            bpm: Some(126.0),
            key: Some("8A".into()),
            rating: 4,
            artwork: artwork::ArtworkWrite::Keep,
        }
    }

    #[test]
    fn artwork_set_replace_and_remove() {
        use artwork::{ArtworkWrite, embedded};
        let dir = tempfile::tempdir().unwrap();
        let p = wav(dir.path(), "a.wav");
        assert_eq!(embedded(&p).unwrap(), None);

        let one = artwork::tests_png(40, 40);
        let set = |data: &Vec<u8>| TagWrite {
            artwork: ArtworkWrite::Set(data.clone()),
            ..full()
        };
        assert!(write(&p, &set(&one)).unwrap());
        assert_eq!(embedded(&p).unwrap().as_ref(), Some(&one));
        assert!(read(&p).unwrap().tags.has_artwork);
        // A mesma imagem não regrava o arquivo.
        assert!(!write(&p, &set(&one)).unwrap());

        // Trocar substitui (continua uma imagem só); ID3v2.3 também guarda.
        let two = artwork::tests_png(50, 20);
        assert!(write_id3v23(&p, &set(&two)).unwrap());
        assert_eq!(embedded(&p).unwrap().as_ref(), Some(&two));

        // Manter não mexe; remover tira.
        assert!(!write(&p, &full()).unwrap());
        assert!(
            write(
                &p,
                &TagWrite {
                    artwork: ArtworkWrite::Remove,
                    ..full()
                }
            )
            .unwrap()
        );
        assert_eq!(embedded(&p).unwrap(), None);
        assert!(!read(&p).unwrap().tags.has_artwork);
    }

    #[test]
    fn write_then_read_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let p = wav(dir.path(), "a.wav");
        assert!(write(&p, &full()).unwrap());

        let t = read(&p).unwrap().tags;
        assert_eq!(t.title.as_deref(), Some("Losing It"));
        assert_eq!(t.artist.as_deref(), Some("Fisher"));
        assert_eq!(t.album.as_deref(), Some("Single"));
        assert_eq!(t.version.as_deref(), Some("Extended Mix"));
        assert_eq!(t.genre.as_deref(), Some("Tech House"));
        assert_eq!(t.comment.as_deref(), Some("peak time"));
        assert_eq!(t.year, Some(2018));
        assert_eq!(t.bpm, Some(126.0));
        assert_eq!(t.key.as_deref(), Some("8A"));
        assert_eq!(t.rating, Some(4));
        // O áudio continua legível e nenhum temporário sobra.
        assert_eq!(read(&p).unwrap().props.sample_rate, Some(44_100));
        assert!(!temp_path(&p).exists());
    }

    #[test]
    fn writing_same_values_does_not_touch_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = wav(dir.path(), "a.wav");
        assert!(write(&p, &full()).unwrap());
        let before = std::fs::read(&p).unwrap();
        assert!(!write(&p, &full()).unwrap());
        assert_eq!(std::fs::read(&p).unwrap(), before);
    }

    #[test]
    fn none_removes_values_and_rating_zero_clears() {
        let dir = tempfile::tempdir().unwrap();
        let p = wav(dir.path(), "a.wav");
        write(&p, &full()).unwrap();
        let cleared = TagWrite {
            title: Some("Losing It".into()),
            ..TagWrite::default()
        };
        assert!(write(&p, &cleared).unwrap());
        let t = read(&p).unwrap().tags;
        assert_eq!(t.title.as_deref(), Some("Losing It"));
        assert_eq!(
            (t.artist, t.bpm, t.rating, t.genre),
            (None, None, None, None)
        );
    }

    #[test]
    fn snapshot_restores_original_tags() {
        let dir = tempfile::tempdir().unwrap();
        let p = wav(dir.path(), "a.wav");
        write(&p, &full()).unwrap();
        let original = read(&p).unwrap().tags;
        let json = serde_json::to_string(&original).unwrap();

        write(
            &p,
            &TagWrite {
                title: Some("Outro".into()),
                ..TagWrite::default()
            },
        )
        .unwrap();
        let back: TagData = serde_json::from_str(&json).unwrap();
        write(&p, &TagWrite::from(&back)).unwrap();
        assert_eq!(read(&p).unwrap().tags, original);
    }

    #[test]
    fn loaded_gives_the_original_tags_and_writes_the_same_tags_in_memory_or_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let a = wav(dir.path(), "a.wav");
        let b = wav(dir.path(), "b.wav");
        write(&a, &full()).unwrap();
        std::fs::copy(&a, &b).unwrap();
        let new = TagWrite {
            title: Some("Outro".into()),
            bpm: Some(140.0),
            ..full()
        };

        let in_memory = load_limited(&a, u64::MAX).unwrap();
        let on_disk = load_limited(&b, 0).unwrap();
        assert!(in_memory.bytes.is_some() && on_disk.bytes.is_none());
        assert_eq!(in_memory.original(), &read(&a).unwrap().tags);
        assert_eq!(on_disk.original(), in_memory.original());

        assert!(in_memory.write(&new).unwrap());
        assert!(on_disk.write(&new).unwrap());
        // A ordem dos quadros ID3 muda de uma gravação para outra (é do lofty), então o que se
        // compara são o tamanho e as tags lidas de volta.
        assert_eq!(
            std::fs::read(&a).unwrap().len(),
            std::fs::read(&b).unwrap().len()
        );
        assert_eq!(read(&a).unwrap().tags, read(&b).unwrap().tags);
        assert_eq!(read(&a).unwrap().tags.title.as_deref(), Some("Outro"));
        assert!(!temp_path(&a).exists() && !temp_path(&b).exists());
        // Nada a mudar: não toca no arquivo.
        let before = std::fs::read(&a).unwrap();
        assert!(!load(&a).unwrap().write(&new).unwrap());
        assert_eq!(std::fs::read(&a).unwrap(), before);
    }

    #[test]
    fn unreadable_file_is_an_error_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.wav");
        std::fs::write(&p, b"lixo").unwrap();
        assert!(write(&p, &full()).is_err());
        assert!(!temp_path(&p).exists());
    }
    /// Benchmark manual da gravação de tags (spec §13.5): mede arquivos por segundo, MB/s do
    /// arquivo e, no Linux, o disco realmente lido e escrito por faixa.
    ///
    /// `cargo test -p djpro-tags --release -- --ignored --nocapture bench_gravacao_tags`
    ///
    /// Variáveis:
    /// - `DJPRO_BENCH_DIR`: pasta com as músicas (**só leitura**: os arquivos são copiados e a
    ///   gravação acontece nas cópias). Sem ela, usa WAVs sintéticos;
    /// - `DJPRO_BENCH_WORK`: onde ficam as cópias (apagadas ao fim). Para medir um HD, aponte
    ///   para uma pasta nele (padrão: pasta temporária do sistema);
    /// - `DJPRO_BENCH_COUNT`: quantos arquivos (padrão 20).
    ///
    /// A cópia deixa os arquivos no cache do sistema, então a leitura sai mais rápida que a de
    /// um disco frio; o que o teste mede de verdade é a escrita e a quantidade de disco usada.
    #[test]
    #[ignore = "benchmark manual"]
    #[allow(
        clippy::print_stdout,
        clippy::cast_precision_loss,
        clippy::too_many_lines
    )]
    fn bench_gravacao_tags() {
        use std::time::Instant;

        /// Força a gravação no disco. No Windows o arquivo precisa ser aberto com escrita.
        fn flush_to_disk(p: &Path) {
            std::fs::OpenOptions::new()
                .write(true)
                .open(p)
                .unwrap()
                .sync_all()
                .unwrap();
        }

        fn proc_io() -> Option<(u64, u64)> {
            let s = std::fs::read_to_string("/proc/self/io").ok()?;
            let get = |k: &str| {
                s.lines()
                    .find(|l| l.starts_with(k))?
                    .split_whitespace()
                    .nth(1)?
                    .parse::<u64>()
                    .ok()
            };
            Some((get("rchar:")?, get("wchar:")?))
        }

        let count: usize = std::env::var("DJPRO_BENCH_COUNT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(20);
        let src_tmp = tempfile::tempdir().unwrap();
        let mut files: Vec<PathBuf> = if let Some(dir) = std::env::var_os("DJPRO_BENCH_DIR") {
            let audio = ["mp3", "flac", "wav", "m4a", "aiff", "aif", "ogg"];
            std::fs::read_dir(dir)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_file()
                        && !p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("._"))
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| audio.contains(&e.to_lowercase().as_str()))
                })
                .collect()
        } else {
            (0..count)
                .map(|i| wav(src_tmp.path(), &format!("faixa-{i:03}.wav")))
                .collect()
        };
        files.sort();
        files.truncate(count);
        assert!(!files.is_empty(), "nenhum arquivo de áudio");

        let work = match std::env::var_os("DJPRO_BENCH_WORK") {
            Some(d) => tempfile::tempdir_in(d).unwrap(),
            None => tempfile::tempdir().unwrap(),
        };
        let copies: Vec<PathBuf> = files
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let to = work.path().join(format!(
                    "{i:03}.{}",
                    f.extension().and_then(|e| e.to_str()).unwrap_or("bin")
                ));
                std::fs::copy(f, &to).unwrap();
                flush_to_disk(&to);
                to
            })
            .collect();
        let bytes: u64 = copies
            .iter()
            .map(|p| std::fs::metadata(p).unwrap().len())
            .sum();

        let w = TagWrite {
            title: Some("Título do benchmark".into()),
            artist: Some("Artista".into()),
            bpm: Some(128.0),
            key: Some("8A".into()),
            ..TagWrite::default()
        };
        let io0 = proc_io();
        let t = Instant::now();
        let mut changed = 0;
        for p in &copies {
            changed += usize::from(write(p, &w).unwrap());
            // Inclui no tempo o que o sistema ainda tinha para gravar no disco.
            flush_to_disk(p);
        }
        let secs = t.elapsed().as_secs_f64();
        let n = copies.len();
        println!(
            "{n} arquivos ({changed} alterados, {} MB): {secs:.2} s, {:.2} faixas/s, {:.1} MB/s do arquivo",
            bytes >> 20,
            n as f64 / secs,
            bytes as f64 / 1_048_576.0 / secs
        );
        if let (Some((r0, w0)), Some((r1, w1))) = (io0, proc_io()) {
            let mb = |b: u64| b as f64 / 1_048_576.0;
            println!(
                "disco por faixa: leu {:.1} MB, escreveu {:.1} MB (arquivo médio {:.1} MB)",
                mb(r1 - r0) / n as f64,
                mb(w1 - w0) / n as f64,
                mb(bytes) / n as f64
            );
        }
    }
}
