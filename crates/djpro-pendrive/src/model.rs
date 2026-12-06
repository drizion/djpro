//! Modelo de biblioteca compartilhado pelos dois formatos (`export.pdb` e `exportLibrary.db`).
//!
//! [`ExportLibrary`] descreve o que o DJPro quer no pendrive em termos de texto e números; cada
//! formato resolve ids, codifica as próprias tabelas e grava.

use std::collections::BTreeSet;

use crate::cues::Cue;

/// Valor que o Rekordbox 7 grava em `content_link` (`0xc0700`) em quase todas as faixas.
pub const CONTENT_LINK: u32 = 0x000c_0700;

/// Tons e os ids que o Rekordbox lhes dá (iguais em todas as bibliotecas): 12 maiores e 12
/// menores, conferidos nas 24 linhas de um `export.pdb` real do Rekordbox 7.2.
pub const KEYS: [(&str, u32); 24] = [
    ("C", 15),
    ("Db", 2),
    ("D", 33),
    ("Eb", 29),
    ("E", 32),
    ("F", 28),
    ("F#", 34),
    ("G", 31),
    ("Ab", 20),
    ("A", 30),
    ("Bb", 35),
    ("B", 9),
    ("Cm", 6),
    ("Dbm", 26),
    ("Dm", 16),
    ("Ebm", 7),
    ("Em", 10),
    ("Fm", 5),
    ("F#m", 8),
    ("Gm", 13),
    ("Abm", 27),
    ("Am", 17),
    ("Bbm", 14),
    ("Bm", 11),
];

/// As oito cores de etiqueta, ids 1 a 8.
pub const COLORS: [&str; 8] = [
    "Pink", "Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple",
];

/// Uma faixa a exportar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportTrack {
    /// Identificador da faixa no pendrive (único, maior que zero).
    pub id: u32,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub label: String,
    /// Tom no estilo do Rekordbox (`Am`, `F#`, `Bb`…), se conhecido.
    pub key: Option<String>,
    /// Caminho do áudio no pendrive, a partir da raiz (`/Contents/Artista/faixa.mp3`).
    pub file_path: String,
    /// Caminho do ANLZ (`/PIONEER/USBANLZ/P001/00000A1B/ANLZ0000.DAT`).
    pub analyze_path: String,
    pub comment: String,
    /// BPM × 100.
    pub tempo_x100: u32,
    pub duration_secs: u16,
    pub year: u16,
    pub bitrate: u32,
    pub sample_rate: u32,
    pub sample_depth: u16,
    pub file_size: u32,
    pub track_number: u32,
    pub disc_number: u16,
    pub play_count: u16,
    /// 0 a 5.
    pub rating: u8,
    /// 0 = sem cor, 1 a 8 (veja [`COLORS`]).
    pub color_id: u8,
    /// `AAAA-MM-DD`: quando entrou na coleção (o que o player mostra em "DATE ADDED").
    pub date_added: String,
    pub date_created: String,
    pub release_date: String,
    pub mix_name: String,
    pub isrc: String,
    /// Caminho da capa no pendrive (`/PIONEER/Artwork/00001/a1.jpg`), se houver.
    pub artwork_path: Option<String>,
    /// O aparelho carrega os hot cues sozinho ao colocar a faixa no deck.
    pub hot_cue_auto_load: bool,
    /// Hot cues e cues de memória (`slot` 0 = memória, 1 a 16 = A a P).
    pub cues: Vec<Cue>,
}

/// Pasta ou playlist, com as faixas na ordem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportPlaylist {
    pub id: u32,
    /// 0 = raiz.
    pub parent_id: u32,
    pub name: String,
    pub is_folder: bool,
    /// Ids de [`ExportTrack::id`], na ordem da playlist.
    pub track_ids: Vec<u32>,
}

/// A biblioteca de um pendrive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportLibrary {
    /// Nome do aparelho (aparece na tela do player).
    pub device_name: String,
    /// `AAAA-MM-DD`.
    pub created_date: String,
    /// Id desta biblioteca (`MASTERDBID`), igual ao do `exportLibrary.db`.
    pub master_db_id: u32,
    pub tracks: Vec<ExportTrack>,
    pub playlists: Vec<ExportPlaylist>,
}

/// Erros ao montar o arquivo.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BuildError {
    #[error("faixa {0} repetida")]
    DuplicateTrack(u32),
    #[error("a faixa precisa de id maior que zero")]
    ZeroTrackId,
    #[error("a playlist {playlist} cita a faixa {track}, que não existe")]
    UnknownTrack { playlist: u32, track: u32 },
    #[error("a data de criação deve ter o formato AAAA-MM-DD")]
    BadDate,
    #[error("tom desconhecido: {0}")]
    UnknownKey(String),
    #[error("uma linha não cabe numa página ({0} bytes)")]
    RowTooLong(usize),
    #[error("erro no banco de dados: {0}")]
    Database(String),
    #[error("erro de criptografia: {0}")]
    Cipher(String),
}

/// Confere ids de faixa e as faixas citadas pelas playlists.
pub fn validate(lib: &ExportLibrary) -> Result<(), BuildError> {
    let mut seen = BTreeSet::new();
    for t in &lib.tracks {
        if t.id == 0 {
            return Err(BuildError::ZeroTrackId);
        }
        if !seen.insert(t.id) {
            return Err(BuildError::DuplicateTrack(t.id));
        }
    }
    for p in &lib.playlists {
        if let Some(&track) = p.track_ids.iter().find(|id| !seen.contains(id)) {
            return Err(BuildError::UnknownTrack {
                playlist: p.id,
                track,
            });
        }
    }
    Ok(())
}
