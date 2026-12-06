//! O que cada tabela do `export.pdb` guarda.
//!
//! Tipos de página (campo `page_type` de [`Table`](super::file::Table)):
//!
//! | tipo | tabela | linha |
//! |---|---|---|
//! | 0 | faixas | [`Track`] |
//! | 1 / 4 | gêneros / gravadoras | [`Named`] (id + texto) |
//! | 2 | artistas | [`Artist`] |
//! | 3 | álbuns | [`Album`] |
//! | 5 | tons (keys) | [`Key`] |
//! | 6 | cores | [`Color`] |
//! | 7 | árvore de playlists | [`PlaylistNode`] |
//! | 8 | faixas das playlists | [`PlaylistEntry`] |
//! | 13 | capas | [`Named`] (id + caminho) |
//! | 16 / 17 / 18 | colunas, categorias, ordenações do navegador | bytes de referência |
//! | 19 | propriedades do aparelho | [`Property`] |
//!
//! Todas as funções `decode_*` olham só os campos que conhecem e devolvem
//! [`PdbError::BadRow`] se a linha for curta demais; as `encode_*` produzem o que o Rekordbox
//! escreve. Ler e codificar de novo preserva os campos (conferido nas 1627 faixas de uma
//! exportação real), mas **não** reproduz os bytes de enchimento e a posição das strings.

use super::PdbError;
use super::strings;

/// Tipos de página.
pub mod table {
    pub const TRACKS: u32 = 0;
    pub const GENRES: u32 = 1;
    pub const ARTISTS: u32 = 2;
    pub const ALBUMS: u32 = 3;
    pub const LABELS: u32 = 4;
    pub const KEYS: u32 = 5;
    pub const COLORS: u32 = 6;
    pub const PLAYLIST_TREE: u32 = 7;
    pub const PLAYLIST_ENTRIES: u32 = 8;
    pub const ARTWORK: u32 = 13;
    pub const COLUMNS: u32 = 16;
    pub const CATEGORIES: u32 = 17;
    pub const SORTS: u32 = 18;
    pub const PROPERTY: u32 = 19;
}

/// Grava o índice da linha na página (vezes 32) nos bytes 2 e 3. Faixa, artista, álbum e
/// `property` abrem com um `u16` de subtipo seguido desse campo; o Rekordbox numera de 0 em
/// cada página e os players da era NXS leem a posição daqui.
pub fn set_index_shift(row: &mut [u8], slot: u16) {
    if let Some(dst) = row.get_mut(2..4) {
        dst.copy_from_slice(&slot.saturating_mul(32).to_le_bytes());
    }
}

fn bad(table: u32, motivo: &'static str) -> PdbError {
    PdbError::BadRow { table, motivo }
}

fn get2(row: &[u8], at: usize) -> u16 {
    row.get(at..at + 2)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

fn get4(row: &[u8], at: usize) -> u32 {
    row.get(at..at + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn put2(row: &mut [u8], at: usize, v: u16) {
    if let Some(d) = row.get_mut(at..at + 2) {
        d.copy_from_slice(&v.to_le_bytes());
    }
}

fn put4(row: &mut [u8], at: usize, v: u32) {
    if let Some(d) = row.get_mut(at..at + 4) {
        d.copy_from_slice(&v.to_le_bytes());
    }
}

// ---------------------------------------------------------------------------------------------
// Faixas
// ---------------------------------------------------------------------------------------------

/// Parte fixa de uma faixa, antes dos 21 ponteiros de string.
const TRACK_FIXED: usize = 0x5e;
/// Quantidade de strings numa faixa.
pub const TRACK_STRINGS: usize = 21;

/// Posição de cada texto no bloco de strings da faixa.
pub mod slot {
    pub const ISRC: usize = 0;
    /// `"ON"` quando o aparelho deve carregar os hot cues sozinho.
    pub const HOT_CUE_AUTO_LOAD: usize = 7;
    /// Data de criação do arquivo.
    pub const DATE_CREATED: usize = 10;
    pub const RELEASE_DATE: usize = 11;
    pub const MIX_NAME: usize = 12;
    /// Caminho do ANLZ (`/PIONEER/USBANLZ/P0xx/0000xxxx/ANLZ0000.DAT`).
    pub const ANALYZE_PATH: usize = 14;
    /// Data em que entrou na coleção: é daqui que os players mostram e ordenam "DATE ADDED".
    pub const DATE_ADDED: usize = 15;
    pub const COMMENT: usize = 16;
    pub const TITLE: usize = 17;
    pub const FILENAME: usize = 19;
    /// Caminho do áudio no pendrive, a partir da raiz (`/Contents/...`).
    pub const FILE_PATH: usize = 20;
}

/// Uma faixa (`DJDBCONTENT` na nomenclatura do firmware).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// `CONTENTLINK`, em `0x04`: o mesmo valor de `content.contentLink` do `exportLibrary.db`.
    pub content_link: u32,
    pub sample_rate: u32,
    pub composer_id: u32,
    pub file_size: u32,
    /// `MASTERCONTENTID`, em `0x14`: id da faixa na biblioteca de origem.
    pub master_content_id: u32,
    /// `MASTERDBID`, em `0x18`: id dessa biblioteca.
    pub master_db_id: u32,
    pub artwork_id: u32,
    pub key_id: u32,
    pub original_artist_id: u32,
    pub label_id: u32,
    pub remixer_id: u32,
    pub bitrate: u32,
    pub track_number: u32,
    /// BPM × 100.
    pub tempo_x100: u32,
    pub genre_id: u32,
    pub album_id: u32,
    pub artist_id: u32,
    pub id: u32,
    pub disc_number: u16,
    pub play_count: u16,
    pub year: u16,
    pub sample_depth: u16,
    pub duration_secs: u16,
    /// `0x29` em todos os exports vistos.
    pub unknown_56: u16,
    pub color_id: u8,
    pub rating: u8,
    /// Código do formato (veja [`audio_file_type`]).
    pub file_type: u16,
    /// `3` em todos os exports vistos.
    pub unknown_5c: u16,
    /// Os 21 textos, indexados por [`slot`].
    pub text: [String; TRACK_STRINGS],
}

impl Default for Track {
    fn default() -> Self {
        Self {
            content_link: 0,
            sample_rate: 0,
            composer_id: 0,
            file_size: 0,
            master_content_id: 0,
            master_db_id: 0,
            artwork_id: 0,
            key_id: 0,
            original_artist_id: 0,
            label_id: 0,
            remixer_id: 0,
            bitrate: 0,
            track_number: 0,
            tempo_x100: 0,
            genre_id: 0,
            album_id: 0,
            artist_id: 0,
            id: 0,
            disc_number: 0,
            play_count: 0,
            year: 0,
            sample_depth: 0,
            duration_secs: 0,
            unknown_56: 0x29,
            color_id: 0,
            rating: 0,
            file_type: 0,
            unknown_5c: 3,
            text: Default::default(),
        }
    }
}

impl Track {
    #[must_use]
    pub fn title(&self) -> &str {
        &self.text[slot::TITLE]
    }

    #[must_use]
    pub fn file_path(&self) -> &str {
        &self.text[slot::FILE_PATH]
    }

    #[must_use]
    pub fn analyze_path(&self) -> &str {
        &self.text[slot::ANALYZE_PATH]
    }
}

/// Código de formato do `DeviceSQL` pela extensão do arquivo (que pode diferir do original quando
/// o export converte para um formato compatível).
#[must_use]
pub fn audio_file_type(filename: &str) -> u16 {
    let ext = filename
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp3" => 1,
        "aac" => 2,
        "mp4" => 3,
        "m4a" => 4,
        "flac" => 5,
        "wav" => 11,
        "aif" | "aiff" => 12,
        _ => 0,
    }
}

/// Lê uma faixa.
///
/// # Errors
///
/// Se a linha não tiver nem a parte fixa e os 21 ponteiros.
pub fn decode_track(row: &[u8]) -> Result<Track, PdbError> {
    if row.len() < TRACK_FIXED + TRACK_STRINGS * 2 {
        return Err(bad(table::TRACKS, "faixa curta demais"));
    }
    let mut text: [String; TRACK_STRINGS] = Default::default();
    for (i, t) in text.iter_mut().enumerate() {
        let ptr = usize::from(get2(row, TRACK_FIXED + i * 2));
        if ptr != 0 {
            *t = strings::decode(row, ptr);
        }
    }
    Ok(Track {
        content_link: get4(row, 0x04),
        sample_rate: get4(row, 0x08),
        composer_id: get4(row, 0x0c),
        file_size: get4(row, 0x10),
        master_content_id: get4(row, 0x14),
        master_db_id: get4(row, 0x18),
        artwork_id: get4(row, 0x1c),
        key_id: get4(row, 0x20),
        original_artist_id: get4(row, 0x24),
        label_id: get4(row, 0x28),
        remixer_id: get4(row, 0x2c),
        bitrate: get4(row, 0x30),
        track_number: get4(row, 0x34),
        tempo_x100: get4(row, 0x38),
        genre_id: get4(row, 0x3c),
        album_id: get4(row, 0x40),
        artist_id: get4(row, 0x44),
        id: get4(row, 0x48),
        disc_number: get2(row, 0x4c),
        play_count: get2(row, 0x4e),
        year: get2(row, 0x50),
        sample_depth: get2(row, 0x52),
        duration_secs: get2(row, 0x54),
        unknown_56: get2(row, 0x56),
        color_id: row[0x58],
        rating: row[0x59],
        file_type: get2(row, 0x5a),
        unknown_5c: get2(row, 0x5c),
        text,
    })
}

/// Codifica uma faixa. Os ponteiros de string são relativos ao começo da linha; strings longas
/// começam em múltiplo de 4. Texto vazio aponta para uma string vazia (o Rekordbox nunca deixa
/// um ponteiro em zero).
#[must_use]
pub fn encode_track(t: &Track) -> Vec<u8> {
    let mut row = vec![0_u8; TRACK_FIXED + TRACK_STRINGS * 2];
    // Subtipo: faixa com ponteiros de 16 bits. Com zero o CDJ-3000 ignora a faixa.
    put2(&mut row, 0x00, 0x24);
    put4(&mut row, 0x04, t.content_link);
    put4(&mut row, 0x08, t.sample_rate);
    put4(&mut row, 0x0c, t.composer_id);
    put4(&mut row, 0x10, t.file_size);
    put4(&mut row, 0x14, t.master_content_id);
    put4(&mut row, 0x18, t.master_db_id);
    put4(&mut row, 0x1c, t.artwork_id);
    put4(&mut row, 0x20, t.key_id);
    put4(&mut row, 0x24, t.original_artist_id);
    put4(&mut row, 0x28, t.label_id);
    put4(&mut row, 0x2c, t.remixer_id);
    put4(&mut row, 0x30, t.bitrate);
    put4(&mut row, 0x34, t.track_number);
    put4(&mut row, 0x38, t.tempo_x100);
    put4(&mut row, 0x3c, t.genre_id);
    put4(&mut row, 0x40, t.album_id);
    put4(&mut row, 0x44, t.artist_id);
    put4(&mut row, 0x48, t.id);
    put2(&mut row, 0x4c, t.disc_number);
    put2(&mut row, 0x4e, t.play_count);
    put2(&mut row, 0x50, t.year);
    put2(&mut row, 0x52, t.sample_depth);
    put2(&mut row, 0x54, t.duration_secs);
    put2(&mut row, 0x56, t.unknown_56);
    row[0x58] = t.color_id;
    row[0x59] = t.rating;
    put2(&mut row, 0x5a, t.file_type);
    put2(&mut row, 0x5c, t.unknown_5c);
    for (i, text) in t.text.iter().enumerate() {
        let at = strings::push(&mut row, text);
        put2(
            &mut row,
            TRACK_FIXED + i * 2,
            u16::try_from(at).unwrap_or(0),
        );
    }
    row
}

// ---------------------------------------------------------------------------------------------
// Tabelas de nomes
// ---------------------------------------------------------------------------------------------

/// Gêneros, gravadoras e capas: `id` (u32) e um texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub id: u32,
    pub text: String,
}

/// # Errors
///
/// Se a linha tiver menos de 5 bytes.
pub fn decode_named(row: &[u8]) -> Result<Named, PdbError> {
    if row.len() < 5 {
        return Err(bad(table::GENRES, "linha de nome curta demais"));
    }
    Ok(Named {
        id: get4(row, 0),
        text: strings::decode(row, 4),
    })
}

#[must_use]
pub fn encode_named(n: &Named) -> Vec<u8> {
    let mut row = n.id.to_le_bytes().to_vec();
    row.extend_from_slice(&strings::encode(&n.text));
    row
}

/// Tom musical: o id aparece duas vezes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub id: u32,
    pub name: String,
}

/// # Errors
///
/// Se a linha tiver menos de 9 bytes.
pub fn decode_key(row: &[u8]) -> Result<Key, PdbError> {
    if row.len() < 9 {
        return Err(bad(table::KEYS, "tom curto demais"));
    }
    Ok(Key {
        id: get4(row, 0),
        name: strings::decode(row, 8),
    })
}

#[must_use]
pub fn encode_key(k: &Key) -> Vec<u8> {
    let mut row = k.id.to_le_bytes().to_vec();
    row.extend_from_slice(&k.id.to_le_bytes());
    row.extend_from_slice(&strings::encode(&k.name));
    row
}

/// Cor (etiqueta de cor da faixa).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Color {
    pub id: u16,
    pub name: String,
}

/// # Errors
///
/// Se a linha tiver menos de 9 bytes.
pub fn decode_color(row: &[u8]) -> Result<Color, PdbError> {
    if row.len() < 9 {
        return Err(bad(table::COLORS, "cor curta demais"));
    }
    Ok(Color {
        id: get2(row, 5),
        name: strings::decode(row, 8),
    })
}

/// Quatro zeros, o id em um byte, o id em dois, um byte de enchimento e o nome.
#[must_use]
pub fn encode_color(c: &Color) -> Vec<u8> {
    let mut row = vec![0_u8; 8];
    row[4] = u8::try_from(c.id).unwrap_or(0);
    put2(&mut row, 5, c.id);
    row.extend_from_slice(&strings::encode(&c.name));
    row
}

// ---------------------------------------------------------------------------------------------
// Artistas e álbuns
// ---------------------------------------------------------------------------------------------

/// Artista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artist {
    pub id: u32,
    pub name: String,
}

/// # Errors
///
/// Se a linha tiver menos de 10 bytes.
pub fn decode_artist(row: &[u8]) -> Result<Artist, PdbError> {
    if row.len() < 10 {
        return Err(bad(table::ARTISTS, "artista curto demais"));
    }
    // Subtipo 0x64: o nome está longe e o deslocamento ocupa dois bytes em 0x0a.
    let at = if get2(row, 0) == 0x64 {
        usize::from(get2(row, 0x0a))
    } else {
        usize::from(row[0x09])
    };
    Ok(Artist {
        id: get4(row, 4),
        name: if at == 0 {
            String::new()
        } else {
            strings::decode(row, at)
        },
    })
}

/// Nome curto em `0x0a`; nome longo ou UTF-16 em `0x0c`, depois de dois zeros.
#[must_use]
pub fn encode_artist(a: &Artist) -> Vec<u8> {
    let mut row = vec![0_u8; 10];
    put2(&mut row, 0, 0x60);
    put4(&mut row, 4, a.id);
    row[8] = 0x03;
    let at = strings::push(&mut row, &a.name);
    row[9] = u8::try_from(at).unwrap_or(0x0a);
    row
}

/// Álbum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Album {
    pub id: u32,
    pub artist_id: u32,
    pub name: String,
}

/// # Errors
///
/// Se a linha tiver menos de 0x16 bytes.
pub fn decode_album(row: &[u8]) -> Result<Album, PdbError> {
    if row.len() < 0x16 {
        return Err(bad(table::ALBUMS, "álbum curto demais"));
    }
    let at = usize::from(row[0x15]);
    Ok(Album {
        id: get4(row, 0x0c),
        artist_id: get4(row, 0x08),
        name: if at == 0 {
            String::new()
        } else {
            strings::decode(row, at)
        },
    })
}

/// O id é a quarta palavra e o artista a terceira (o contrário faz o player ler id 0).
#[must_use]
pub fn encode_album(a: &Album) -> Vec<u8> {
    let mut row = vec![0_u8; 0x16];
    put2(&mut row, 0, 0x80);
    put4(&mut row, 0x08, a.artist_id);
    put4(&mut row, 0x0c, a.id);
    row[0x14] = 0x03;
    let at = strings::push(&mut row, &a.name);
    row[0x15] = u8::try_from(at).unwrap_or(0x16);
    row
}

// ---------------------------------------------------------------------------------------------
// Playlists
// ---------------------------------------------------------------------------------------------

/// Pasta ou playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistNode {
    pub id: u32,
    /// 0 = raiz.
    pub parent_id: u32,
    pub sort_order: u32,
    pub is_folder: bool,
    pub name: String,
}

/// Onde começa o nome numa linha de playlist.
const PLAYLIST_NAME_AT: usize = 20;

/// # Errors
///
/// Se a linha for menor que as cinco palavras e um byte de nome.
pub fn decode_playlist_node(row: &[u8]) -> Result<PlaylistNode, PdbError> {
    if row.len() <= PLAYLIST_NAME_AT {
        return Err(bad(table::PLAYLIST_TREE, "playlist curta demais"));
    }
    Ok(PlaylistNode {
        parent_id: get4(row, 0),
        sort_order: get4(row, 8),
        id: get4(row, 12),
        is_folder: get4(row, 16) != 0,
        name: strings::decode(row, PLAYLIST_NAME_AT),
    })
}

/// Pai, uma palavra que o Rekordbox deixa em zero, ordem, id, flag de pasta e o nome.
#[must_use]
pub fn encode_playlist_node(n: &PlaylistNode) -> Vec<u8> {
    let mut row = Vec::with_capacity(PLAYLIST_NAME_AT + n.name.len() + 2);
    row.extend_from_slice(&n.parent_id.to_le_bytes());
    row.extend_from_slice(&0_u32.to_le_bytes());
    row.extend_from_slice(&n.sort_order.to_le_bytes());
    row.extend_from_slice(&n.id.to_le_bytes());
    row.extend_from_slice(&u32::from(n.is_folder).to_le_bytes());
    row.extend_from_slice(&strings::encode(&n.name));
    row
}

/// Uma faixa dentro de uma playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaylistEntry {
    /// Posição na playlist, a partir de 1.
    pub entry_index: u32,
    pub track_id: u32,
    pub playlist_id: u32,
}

/// # Errors
///
/// Se a linha tiver menos de 12 bytes.
pub fn decode_playlist_entry(row: &[u8]) -> Result<PlaylistEntry, PdbError> {
    if row.len() < 12 {
        return Err(bad(table::PLAYLIST_ENTRIES, "entrada curta demais"));
    }
    Ok(PlaylistEntry {
        entry_index: get4(row, 0),
        track_id: get4(row, 4),
        playlist_id: get4(row, 8),
    })
}

#[must_use]
pub fn encode_playlist_entry(e: PlaylistEntry) -> Vec<u8> {
    let mut row = Vec::with_capacity(12);
    row.extend_from_slice(&e.entry_index.to_le_bytes());
    row.extend_from_slice(&e.track_id.to_le_bytes());
    row.extend_from_slice(&e.playlist_id.to_le_bytes());
    row
}

// ---------------------------------------------------------------------------------------------
// Propriedades do aparelho
// ---------------------------------------------------------------------------------------------

/// A única linha viva da tabela 19: cópia da `property` do `exportLibrary.db` mais a cor de
/// fundo da Device Library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub device_name: String,
    /// `"1000"` nos exports do Rekordbox 7.
    pub db_version: String,
    /// Quantidade de faixas.
    pub contents: u32,
    /// `AAAA-MM-DD`.
    pub created_date: String,
    /// 0 = padrão, 1 a 8 = rosa … roxo.
    pub background_color: u8,
}

/// Versão do banco que o Rekordbox grava.
pub const DB_VERSION: &str = "1000";

/// Os dois bytes entre a data e a versão (significado desconhecido).
const PROPERTY_GAP: [u8; 2] = [0x19, 0x1e];

/// # Errors
///
/// Se não tiver o formato conhecido (`0x0280`, data, `19 1e`, versão, nome).
pub fn decode_property(row: &[u8]) -> Result<Property, PdbError> {
    let err = || bad(table::PROPERTY, "propriedades fora do formato conhecido");
    if get2(row, 0) != 0x0280 {
        return Err(err());
    }
    let date_at = 0x0c;
    let gap_at = date_at + strings::encoded_len(row, date_at).ok_or_else(err)?;
    if row.get(gap_at..gap_at + 2) != Some(&PROPERTY_GAP) {
        return Err(err());
    }
    let version_at = gap_at + 2;
    let name_at = version_at + strings::encoded_len(row, version_at).ok_or_else(err)?;
    strings::encoded_len(row, name_at).ok_or_else(err)?;
    Ok(Property {
        device_name: strings::decode(row, name_at),
        db_version: strings::decode(row, version_at),
        contents: get4(row, 4),
        created_date: strings::decode(row, date_at),
        background_color: row[9],
    })
}

/// `None` se a data não tiver 10 bytes ASCII ou a versão não for ASCII.
#[must_use]
pub fn encode_property(p: &Property) -> Option<Vec<u8>> {
    if p.created_date.len() != 10 || !p.created_date.is_ascii() || !p.db_version.is_ascii() {
        return None;
    }
    let mut row = vec![0x80, 0x02, 0x00, 0x00];
    row.extend_from_slice(&p.contents.to_le_bytes());
    row.extend_from_slice(&[0x00, p.background_color, 0x00, 0x00]);
    row.extend_from_slice(&strings::encode(&p.created_date));
    row.extend_from_slice(&PROPERTY_GAP);
    row.extend_from_slice(&strings::encode(&p.db_version));
    row.extend_from_slice(&strings::encode(&p.device_name));
    row.extend_from_slice(&[0; 8]);
    while !row.len().is_multiple_of(4) {
        row.push(0);
    }
    Some(row)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn cor_como_no_rekordbox() {
        // `00 00 00 00 01 01 00 00 09 "Red"` do export real (id 2: `02 02 00`).
        let esperado = [0, 0, 0, 0, 2, 2, 0, 0, 0x09, b'R', b'e', b'd'];
        let c = Color {
            id: 2,
            name: "Red".into(),
        };
        assert_eq!(encode_color(&c), esperado);
        assert_eq!(decode_color(&esperado).unwrap(), c);
    }

    #[test]
    fn album_com_id_na_quarta_palavra() {
        // Álbum 1 "Freak EP", sem artista, escrito pelo Rekordbox 7.2.11.
        let mut esperado = vec![0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        esperado.extend_from_slice(&[0, 0, 0, 0, 0x03, 0x16, 0x13]);
        esperado.extend_from_slice(b"Freak EP");
        let a = Album {
            id: 1,
            artist_id: 0,
            name: "Freak EP".into(),
        };
        assert_eq!(encode_album(&a), esperado);
        assert_eq!(decode_album(&esperado).unwrap(), a);
    }

    #[test]
    fn artista_com_nome_longo_comeca_em_0x0c() {
        // `60 00 e0 03 76 00 00 00 03 0c 00 00` antes de `90 0e 00 00 "LÜRUM"`.
        let a = Artist {
            id: 0x76,
            name: "LÜRUM".into(),
        };
        let mut row = encode_artist(&a);
        assert_eq!(&row[8..12], [0x03, 0x0c, 0, 0]);
        assert_eq!(row[12], 0x90);
        set_index_shift(&mut row, 0x1f);
        assert_eq!(&row[..4], [0x60, 0, 0xe0, 0x03]);
        assert_eq!(decode_artist(&row).unwrap(), a);
        let curto = encode_artist(&Artist {
            id: 1,
            name: "Ana".into(),
        });
        assert_eq!(curto[9], 0x0a);
    }

    #[test]
    fn playlist_com_cinco_palavras() {
        let n = PlaylistNode {
            id: 1,
            parent_id: 0,
            sort_order: 0,
            is_folder: false,
            name: "NP3-TEST-MP3".into(),
        };
        let row = encode_playlist_node(&n);
        assert_eq!(row[12], 1);
        assert_eq!(row[20], 0x1b);
        assert_eq!(decode_playlist_node(&row).unwrap(), n);
        let e = PlaylistEntry {
            entry_index: 1,
            track_id: 7,
            playlist_id: 1,
        };
        assert_eq!(decode_playlist_entry(&encode_playlist_entry(e)).unwrap(), e);
    }

    #[test]
    fn property_ida_e_volta_e_recusa_data_errada() {
        let p = Property {
            device_name: "DJPro".into(),
            db_version: DB_VERSION.into(),
            contents: 42,
            created_date: "2026-12-06".into(),
            background_color: 7,
        };
        let row = encode_property(&p).unwrap();
        assert_eq!(row.len() % 4, 0);
        assert_eq!(row[9], 7);
        assert_eq!(decode_property(&row).unwrap(), p);
        let ruim = Property {
            created_date: "2026-12-6".into(),
            ..p
        };
        assert!(encode_property(&ruim).is_none());
    }

    #[test]
    fn faixa_ida_e_volta_com_texto_longo() {
        let mut t = Track {
            id: 5,
            tempo_x100: 12_850,
            duration_secs: 245,
            rating: 3,
            file_type: audio_file_type("a.FLAC"),
            ..Track::default()
        };
        t.text[slot::TITLE] = "Música — ünïcode".into();
        t.text[slot::FILE_PATH] = "/Contents/Artista/Álbum/faixa.flac".into();
        t.text[slot::HOT_CUE_AUTO_LOAD] = "ON".into();
        let row = encode_track(&t);
        assert_eq!(get2(&row, 0), 0x24);
        assert_eq!(decode_track(&row).unwrap(), t);
        assert_eq!(t.file_type, 5);
        assert!(decode_track(&row[..50]).is_err());
    }

    #[test]
    fn tom_repete_o_id() {
        let k = Key {
            id: 3,
            name: "Am".into(),
        };
        let row = encode_key(&k);
        assert_eq!(&row[..8], [3, 0, 0, 0, 3, 0, 0, 0]);
        assert_eq!(decode_key(&row).unwrap(), k);
        let n = Named {
            id: 9,
            text: "House".into(),
        };
        assert_eq!(decode_named(&encode_named(&n)).unwrap(), n);
    }
}
