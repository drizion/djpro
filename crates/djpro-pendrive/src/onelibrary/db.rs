//! Montar e ler o `exportLibrary.db` (esquema, tabelas de referência, faixas, playlists, cues).
//!
//! O banco é um SQLite comum cifrado por página (veja [`super::sqlcipher`]); o `SQLCipher` exige
//! que cada página reserve 80 bytes no fim (IV + HMAC), o que se declara no byte 20 do cabeçalho
//! do SQLite. Em vez de depender do `SQLCipher` nativo (que conflita com o SQLite que o resto do
//! DJPro usa), o banco nasce de uma imagem vazia que já declara essa reserva: o SQLite a respeita
//! ao abrir, e tudo que se grava depois cabe nas páginas de 4016 bytes úteis. A imagem pronta é
//! cifrada por [`super::sqlcipher::encrypt_image`].
//!
//! # Evidência
//!
//! O esquema, as tabelas `menuItem`, `category`, `sort`, `color` e `key` vêm de um
//! `exportLibrary.db` real do Rekordbox 7.2 (e do `rbxport`); a leitura e a gravação foram
//! conferidas por ida e volta e pela leitura do banco real. Nenhum aparelho físico validou o
//! arquivo que o DJPro grava.

use std::collections::BTreeMap;
use std::io::Cursor;

use rusqlite::{Connection, OptionalExtension, params};

use crate::cues::Cue;
use crate::model::{
    BuildError, COLORS, CONTENT_LINK, ExportLibrary, ExportPlaylist, ExportTrack, KEYS, validate,
};
use crate::pdb::rows::audio_file_type;

use super::sqlcipher::{self, PAGE_SIZE, RESERVE};

/// `property.dbVersion` que o Rekordbox 7.2.19 grava no `exportLibrary.db`.
pub const DB_VERSION: &str = "10000";

/// Bits de análise (`content.analysedBits`) de uma faixa analisada com grade e ondas: o valor
/// mais comum nos exports reais (`0x29`).
pub const ANALYSED_BITS: i64 = 0x29;

/// O esquema, como no export real: 22 tabelas (várias ficam vazias mas precisam existir) e 4
/// índices.
const SCHEMA: &[&str] = &[
    "CREATE TABLE album(album_id integer primary key, name varchar, artist_id integer, image_id integer, isComplation integer, nameForSearch varchar)",
    "CREATE TABLE artist(artist_id integer primary key, name varchar, nameForSearch varchar)",
    "CREATE TABLE category(category_id integer primary key, menuItem_id integer, sequenceNo integer, isVisible integer)",
    "CREATE TABLE color(color_id integer primary key, name varchar)",
    "CREATE TABLE content(content_id integer primary key, title varchar, titleForSearch varchar, subtitle varchar, bpmx100 integer, length integer, trackNo integer, discNo integer, artist_id_artist integer, artist_id_remixer integer, artist_id_originalArtist integer, artist_id_composer integer, artist_id_lyricist integer, album_id integer, genre_id integer, label_id integer, key_id integer, color_id integer, image_id integer, djComment varchar, rating integer, releaseYear integer, releaseDate varchar, dateCreated varchar, dateAdded varchar, path varchar, fileName varchar, fileSize integer, fileType integer, bitrate integer, bitDepth integer, samplingRate integer, isrc varchar, djPlayCount integer, isHotCueAutoLoadOn integer, isKuvoDeliverStatusOn integer, kuvoDeliveryComment varchar, masterDbId integer, masterContentId integer, analysisDataFilePath varchar, analysedBits integer, contentLink integer, hasModified integer, cueUpdateCount integer, analysisDataUpdateCount integer, informationUpdateCount integer)",
    "CREATE TABLE cue(cue_id integer primary key, content_id integer, kind integer, colorTableIndex integer, cueComment varchar, isActiveLoop integer, beatLoopNumerator integer, beatLoopDenominator integer, inUsec integer, outUsec integer, in150FramePerSec integer, out150FramePerSec integer, inMpegFrameNumber integer, outMpegFrameNumber integer, inMpegAbs integer, outMpegAbs integer, inDecodingStartFramePosition integer, outDecodingStartFramePosition integer, inFileOffsetInBlock integer, OutFileOffsetInBlock integer, inNumberOfSampleInBlock integer, outNumberOfSampleInBlock integer)",
    "CREATE TABLE genre(genre_id integer primary key, name varchar)",
    "CREATE TABLE history(history_id integer primary key, sequenceNo integer, name varchar, attribute integer, history_id_parent integer)",
    "CREATE TABLE history_content(history_id integer, content_id integer, sequenceNo integer)",
    "CREATE TABLE hotCueBankList(hotCueBankList_id integer primary key, sequenceNo integer, name varchar, image_id integer, attribute integer, hotCueBankList_id_parent integer)",
    "CREATE TABLE hotCueBankList_cue(hotCueBankList_id integer, cue_id integer, sequenceNo integer)",
    "CREATE TABLE image(image_id integer primary key, path varchar)",
    "CREATE TABLE key(key_id integer primary key, name varchar)",
    "CREATE TABLE label(label_id integer primary key, name varchar)",
    "CREATE TABLE menuItem(menuItem_id integer primary key, kind integer, name varchar)",
    "CREATE TABLE myTag(myTag_id integer primary key, sequenceNo integer, name varchar, attribute integer, myTag_id_parent integer)",
    "CREATE TABLE myTag_content(myTag_id integer, content_id integer)",
    "CREATE TABLE playlist(playlist_id integer primary key, sequenceNo integer, name varchar, image_id integer, attribute integer, playlist_id_parent integer)",
    "CREATE TABLE playlist_content(playlist_id integer, content_id integer, sequenceNo integer)",
    "CREATE TABLE property(deviceName varchar, dbVersion varchar, numberOfContents integer, createdDate varchar, backGroundColorType integer, myTagMasterDBID integer)",
    "CREATE TABLE recommendedLike(content_id_1 integer, content_id_2 integer, rating integer, createdDate integer)",
    "CREATE TABLE sort(sort_id integer primary key, menuItem_id integer, sequenceNo integer, isVisible integer, isSelectedAsSubColumn integer)",
    "CREATE INDEX index_hotCueBankList_cue_hotCueBankList_id on hotCueBankList_cue(hotCueBankList_id)",
    "CREATE INDEX index_myTag_content_content_id on myTag_content(content_id)",
    "CREATE INDEX index_myTag_content_myTag_id on myTag_content(myTag_id)",
    "CREATE INDEX index_playlist_content_playlist_id on playlist_content(playlist_id)",
];

/// Itens de menu do navegador: `(menuItem_id, kind, nome)`. Os nomes vão entre U+FFFA e U+FFFB
/// (marcadores de anotação intercalada), como o Rekordbox sinaliza texto traduzível; sem eles o
/// aparelho mostra inglês seja qual for o idioma.
const MENU_ITEMS: &[(i64, i64, &str)] = &[
    (1, 128, "GENRE"),
    (2, 129, "ARTIST"),
    (3, 130, "ALBUM"),
    (4, 131, "TRACK"),
    (5, 133, "BPM"),
    (6, 134, "RATING"),
    (7, 135, "YEAR"),
    (8, 136, "REMIXER"),
    (9, 137, "LABEL"),
    (10, 138, "ORIGINAL ARTIST"),
    (11, 139, "KEY"),
    (12, 141, "CUE"),
    (13, 142, "COLOR"),
    (14, 146, "TIME"),
    (15, 147, "BITRATE"),
    (16, 148, "FILE NAME"),
    (17, 132, "PLAYLIST"),
    (18, 152, "HOT CUE BANK"),
    (19, 149, "HISTORY"),
    (20, 145, "SEARCH"),
    (21, 150, "COMMENTS"),
    (22, 140, "DATE ADDED"),
    (23, 151, "DJ PLAY COUNT"),
    (24, 144, "FOLDER"),
    (25, 161, "DEFAULT"),
    (26, 162, "ALPHABET"),
    (27, 170, "MATCHING"),
];

/// Categorias do navegador (padrão): `(category_id, menuItem_id, sequenceNo, isVisible)`.
const CATEGORIES: &[(i64, i64, i64, i64)] = &[
    (1, 1, 0, 0),
    (2, 2, 1, 1),
    (3, 3, 2, 1),
    (4, 4, 3, 1),
    (5, 17, 5, 1),
    (6, 5, 0, 0),
    (7, 6, 0, 0),
    (8, 7, 0, 0),
    (9, 8, 0, 0),
    (10, 9, 0, 0),
    (11, 10, 0, 0),
    (12, 11, 4, 1),
    (15, 13, 0, 0),
    (17, 24, 9, 1),
    (18, 20, 7, 1),
    (19, 14, 0, 0),
    (20, 15, 0, 0),
    (21, 16, 0, 0),
    (22, 19, 6, 1),
    (23, 18, 0, 0),
    (26, 27, 8, 1),
    (27, 22, 10, 1),
];

/// Ordenações (padrão): `(sort_id, menuItem_id, sequenceNo, isVisible, isSelectedAsSubColumn)`.
const SORTS: &[(i64, i64, i64, i64, i64)] = &[
    (0, 25, 1, 1, 0),
    (1, 26, 2, 1, 0),
    (2, 2, 3, 1, 0),
    (3, 3, 4, 1, 0),
    (4, 5, 5, 1, 0),
    (5, 6, 6, 1, 0),
    (6, 1, 0, 0, 0),
    (7, 21, 0, 0, 0),
    (8, 14, 0, 0, 0),
    (9, 8, 0, 0, 0),
    (10, 9, 0, 0, 0),
    (11, 10, 0, 0, 0),
    (12, 11, 7, 1, 0),
    (13, 15, 0, 0, 0),
    (15, 13, 0, 0, 0),
    (16, 23, 0, 0, 0),
    (17, 22, 0, 0, 0),
];

impl From<rusqlite::Error> for BuildError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e.to_string())
    }
}

/// Imagem de um banco SQLite vazio, de uma página, com páginas de 4096 bytes e reserva de 80
/// (a do `SQLCipher`), em modo de diário clássico (sem arquivos `-wal`/`-shm` no pendrive).
fn empty_image() -> Vec<u8> {
    let mut page = vec![0_u8; PAGE_SIZE];
    page[..16].copy_from_slice(&sqlcipher::SQLITE_MAGIC);
    page[16..18].copy_from_slice(&4096_u16.to_be_bytes());
    page[18] = 1; // versão de escrita: diário clássico
    page[19] = 1; // versão de leitura
    page[20] = u8::try_from(RESERVE).unwrap_or(80);
    page[21] = 64; // fração máxima de carga embutida
    page[22] = 32; // fração mínima
    page[23] = 32; // fração mínima nas folhas
    page[24..28].copy_from_slice(&1_u32.to_be_bytes()); // contador de mudanças
    page[28..32].copy_from_slice(&1_u32.to_be_bytes()); // tamanho em páginas
    page[44..48].copy_from_slice(&4_u32.to_be_bytes()); // formato do esquema
    page[56..60].copy_from_slice(&1_u32.to_be_bytes()); // texto UTF-8
    page[92..96].copy_from_slice(&1_u32.to_be_bytes()); // versão-válida-para
    page[96..100].copy_from_slice(&3_045_000_u32.to_be_bytes());
    // Folha vazia da tabela `sqlite_schema`: tipo 0x0d, sem células, conteúdo a partir do fim da
    // área útil.
    page[100] = 0x0d;
    let usable = u16::try_from(PAGE_SIZE - RESERVE).unwrap_or(0);
    page[105..107].copy_from_slice(&usable.to_be_bytes());
    page
}

/// Abre a imagem em memória (gravável).
fn open_image(image: &[u8]) -> rusqlite::Result<Connection> {
    let mut conn = Connection::open_in_memory()?;
    conn.deserialize_read_exact(rusqlite::MAIN_DB, Cursor::new(image), image.len(), false)?;
    Ok(conn)
}

/// Ids sequenciais, a partir de 1, para textos distintos (o texto vazio vira `NULL`).
#[derive(Debug, Default)]
struct Ids {
    ids: BTreeMap<String, i64>,
    order: Vec<String>,
}

impl Ids {
    fn get(&mut self, text: &str) -> Option<i64> {
        if text.is_empty() {
            return None;
        }
        if let Some(&id) = self.ids.get(text) {
            return Some(id);
        }
        self.order.push(text.to_owned());
        let id = i64::try_from(self.order.len()).unwrap_or(i64::MAX);
        self.ids.insert(text.to_owned(), id);
        Some(id)
    }
}

fn insert_reference(tx: &rusqlite::Transaction<'_>) -> rusqlite::Result<()> {
    for ddl in SCHEMA {
        tx.execute(ddl, [])?;
    }
    for (id, kind, name) in MENU_ITEMS {
        tx.execute(
            "INSERT INTO menuItem (menuItem_id, kind, name) VALUES (?1, ?2, ?3)",
            params![id, kind, format!("\u{FFFA}{name}\u{FFFB}")],
        )?;
    }
    for (id, menu, seq, visible) in CATEGORIES {
        tx.execute(
            "INSERT INTO category (category_id, menuItem_id, sequenceNo, isVisible) VALUES (?1, ?2, ?3, ?4)",
            params![id, menu, seq, visible],
        )?;
    }
    for (id, menu, seq, visible, sub) in SORTS {
        tx.execute(
            "INSERT INTO sort (sort_id, menuItem_id, sequenceNo, isVisible, isSelectedAsSubColumn) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, menu, seq, visible, sub],
        )?;
    }
    for (id, name) in (1_i64..).zip(COLORS) {
        tx.execute(
            "INSERT INTO color (color_id, name) VALUES (?1, ?2)",
            params![id, name],
        )?;
    }
    for (name, id) in KEYS {
        tx.execute(
            "INSERT INTO key (key_id, name) VALUES (?1, ?2)",
            params![id, name],
        )?;
    }
    Ok(())
}

/// Ids já resolvidos de uma faixa.
struct TrackIds {
    artist: Option<i64>,
    album: Option<i64>,
    genre: Option<i64>,
    label: Option<i64>,
    key: Option<i64>,
    image: Option<i64>,
}

fn insert_content(
    tx: &rusqlite::Transaction<'_>,
    t: &ExportTrack,
    master_db_id: u32,
    ids: &TrackIds,
) -> rusqlite::Result<()> {
    let filename = t.file_path.rsplit('/').next().unwrap_or_default();
    tx.execute(
        "INSERT INTO content (content_id, title, titleForSearch, subtitle, bpmx100, length, trackNo, discNo, \
         artist_id_artist, album_id, genre_id, label_id, key_id, color_id, image_id, djComment, rating, \
         releaseYear, releaseDate, dateCreated, dateAdded, path, fileName, fileSize, fileType, bitrate, \
         bitDepth, samplingRate, isrc, djPlayCount, isHotCueAutoLoadOn, isKuvoDeliverStatusOn, \
         kuvoDeliveryComment, masterDbId, masterContentId, analysisDataFilePath, analysedBits, \
         contentLink, hasModified, cueUpdateCount, analysisDataUpdateCount, informationUpdateCount) \
         VALUES (?1, ?2, ?2, '', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, \
         ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, 0, '', ?30, ?31, ?32, ?33, ?34, 0, 0, 0, 0)",
        params![
            i64::from(t.id),
            t.title,
            i64::from(t.tempo_x100),
            i64::from(t.duration_secs),
            i64::from(t.track_number),
            i64::from(t.disc_number),
            ids.artist,
            ids.album,
            ids.genre,
            ids.label,
            ids.key,
            i64::from(t.color_id),
            ids.image,
            t.comment,
            i64::from(t.rating),
            i64::from(t.year),
            t.release_date,
            t.date_created,
            t.date_added,
            t.file_path,
            filename,
            i64::from(t.file_size),
            i64::from(audio_file_type(filename)),
            i64::from(t.bitrate),
            i64::from(t.sample_depth),
            i64::from(t.sample_rate),
            t.isrc,
            i64::from(t.play_count),
            i64::from(t.hot_cue_auto_load),
            i64::from(master_db_id),
            i64::from(t.id),
            t.analyze_path,
            ANALYSED_BITS,
            i64::from(CONTENT_LINK),
        ],
    )
    ?;
    Ok(())
}

/// Monta a imagem SQLite (sem cifra) do `exportLibrary.db`.
///
/// # Errors
///
/// Se a biblioteca for inválida ou o SQLite falhar.
pub fn build_plain_image(lib: &ExportLibrary) -> Result<Vec<u8>, BuildError> {
    validate(lib)?;
    if lib.created_date.len() != 10 || !lib.created_date.is_ascii() {
        return Err(BuildError::BadDate);
    }
    let mut conn = open_image(&empty_image())?;
    let tx = conn.transaction()?;
    insert_reference(&tx)?;

    let (mut artists, mut genres, mut labels, mut images) = (
        Ids::default(),
        Ids::default(),
        Ids::default(),
        Ids::default(),
    );
    let mut albums: BTreeMap<(Option<i64>, String), i64> = BTreeMap::new();
    for t in &lib.tracks {
        let artist_id = artists.get(&t.artist);
        let album_id = if t.album.is_empty() {
            None
        } else {
            let next = i64::try_from(albums.len() + 1).unwrap_or(i64::MAX);
            Some(*albums.entry((artist_id, t.album.clone())).or_insert(next))
        };
        let key_id = match &t.key {
            None => None,
            Some(k) => Some(
                KEYS.iter()
                    .find(|(name, _)| name == k)
                    .map(|&(_, id)| i64::from(id))
                    .ok_or_else(|| BuildError::UnknownKey(k.clone()))?,
            ),
        };
        let ids = TrackIds {
            artist: artist_id,
            album: album_id,
            genre: genres.get(&t.genre),
            label: labels.get(&t.label),
            key: key_id,
            image: t.artwork_path.as_deref().and_then(|p| images.get(p)),
        };
        insert_content(&tx, t, lib.master_db_id, &ids)?;
        insert_cues(&tx, i64::from(t.id), &t.cues)?;
    }
    insert_lookup(&tx, "artist", "artist_id", &artists, true)?;
    insert_lookup(&tx, "genre", "genre_id", &genres, false)?;
    insert_lookup(&tx, "label", "label_id", &labels, false)?;
    for (path, id) in &images.ids {
        tx.execute(
            "INSERT INTO image (image_id, path) VALUES (?1, ?2)",
            params![id, path],
        )?;
    }
    for ((artist_id, name), id) in &albums {
        tx.execute(
            "INSERT INTO album (album_id, name, artist_id, image_id, isComplation, nameForSearch) VALUES (?1, ?2, ?3, NULL, 0, ?2)",
            params![id, name, artist_id],
        )
        ?;
    }
    insert_playlists(&tx, &lib.playlists)?;
    tx.execute(
        "INSERT INTO property (deviceName, dbVersion, numberOfContents, createdDate, backGroundColorType, myTagMasterDBID) \
         VALUES (?1, ?2, ?3, ?4, 0, 0)",
        params![
            lib.device_name,
            DB_VERSION,
            i64::try_from(lib.tracks.len()).unwrap_or(i64::MAX),
            lib.created_date
        ],
    )
    ?;
    tx.commit()?;
    let data = conn.serialize(rusqlite::MAIN_DB)?;
    Ok(data.to_vec())
}

fn insert_lookup(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    id_column: &str,
    ids: &Ids,
    search: bool,
) -> rusqlite::Result<()> {
    for (id, name) in (1_i64..).zip(&ids.order) {
        if search {
            tx.execute(
                &format!(
                    "INSERT INTO {table} ({id_column}, name, nameForSearch) VALUES (?1, ?2, ?2)"
                ),
                params![id, name],
            )?;
        } else {
            tx.execute(
                &format!("INSERT INTO {table} ({id_column}, name) VALUES (?1, ?2)"),
                params![id, name],
            )?;
        }
    }
    Ok(())
}

fn insert_playlists(
    tx: &rusqlite::Transaction<'_>,
    playlists: &[ExportPlaylist],
) -> rusqlite::Result<()> {
    // A ordem entre irmãos é a ordem em que aparecem.
    let mut next_seq: BTreeMap<u32, i64> = BTreeMap::new();
    for p in playlists {
        let seq = next_seq.entry(p.parent_id).or_insert(0);
        tx.execute(
            "INSERT INTO playlist (playlist_id, sequenceNo, name, image_id, attribute, playlist_id_parent) \
             VALUES (?1, ?2, ?3, NULL, ?4, ?5)",
            params![
                i64::from(p.id),
                *seq,
                p.name,
                i64::from(p.is_folder),
                i64::from(p.parent_id)
            ],
        )?;
        *seq += 1;
        for (n, track) in (1_i64..).zip(&p.track_ids) {
            tx.execute(
                "INSERT INTO playlist_content (playlist_id, content_id, sequenceNo) VALUES (?1, ?2, ?3)",
                params![i64::from(p.id), i64::from(*track), n],
            )?;
        }
    }
    Ok(())
}

/// `kind` do cue no banco: 0 = memória, 1 a 3 = hot cue A–C, 5 a 17 = D–P (o 4 é o loop ativo
/// da memória).
fn db_kind(slot: u8) -> i64 {
    match slot {
        0 => 0,
        1..=3 => i64::from(slot),
        _ => i64::from(slot) + 1,
    }
}

fn slot_of_kind(kind: i64) -> Option<u8> {
    match kind {
        0 | 4 => Some(0),
        1..=3 => u8::try_from(kind).ok(),
        5..=17 => u8::try_from(kind - 1).ok(),
        _ => None,
    }
}

fn insert_cues(
    tx: &rusqlite::Transaction<'_>,
    content_id: i64,
    cues: &[Cue],
) -> rusqlite::Result<()> {
    for c in cues {
        let in_us = i64::from(c.start_ms) * 1000;
        let out_us = c.end_ms.map_or(-1, |e| i64::from(e) * 1000);
        let in_150 = i64::from(c.start_ms) * 150 / 1000;
        let out_150 = c.end_ms.map_or(-1, |e| i64::from(e) * 150 / 1000);
        tx.execute(
            "INSERT INTO cue (content_id, kind, colorTableIndex, cueComment, isActiveLoop, beatLoopNumerator, \
             beatLoopDenominator, inUsec, outUsec, in150FramePerSec, out150FramePerSec) \
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                content_id,
                db_kind(c.slot),
                c.color.map(|(code, _)| i64::from(code)),
                c.comment,
                i64::from(c.beat_loop.0),
                i64::from(c.beat_loop.1),
                in_us,
                out_us,
                in_150,
                out_150
            ],
        )?;
    }
    Ok(())
}

/// Monta o `exportLibrary.db` pronto para o pendrive: `SQLCipher` 4 com a senha do Rekordbox,
/// sal e IVs aleatórios.
///
/// # Errors
///
/// Se a biblioteca for inválida, o SQLite falhar ou não houver aleatoriedade.
pub fn build_export_library(lib: &ExportLibrary) -> Result<Vec<u8>, BuildError> {
    let plain = build_plain_image(lib)?;
    let cipher = |e: &dyn std::fmt::Display| BuildError::Cipher(e.to_string());
    let pass = super::key::passphrase().map_err(|e| cipher(&e))?;
    let salt = sqlcipher::random_salt().map_err(|e| cipher(&e))?;
    sqlcipher::encrypt_image(&plain, pass.as_bytes(), &salt, sqlcipher::random_iv)
        .map_err(|e| cipher(&e))
}

/// Lê um `exportLibrary.db` cifrado, **sem** o `-wal` ao lado (veja [`read_plain_image`]).
///
/// # Errors
///
/// Se a senha estiver errada, o banco estiver corrompido ou fora do esquema esperado.
pub fn read_export_library(bytes: &[u8]) -> Result<ExportLibrary, BuildError> {
    let cipher = |e: &dyn std::fmt::Display| BuildError::Cipher(e.to_string());
    let pass = super::key::passphrase().map_err(|e| cipher(&e))?;
    let (plain, failures) =
        sqlcipher::decrypt_image(bytes, pass.as_bytes()).map_err(|e| cipher(&e))?;
    if failures > 0 {
        return Err(BuildError::Cipher(format!(
            "{failures} página(s) com HMAC inválido"
        )));
    }
    read_plain_image(plain)
}

/// Lê a imagem SQLite já decifrada. Um banco em modo WAL (bytes 18 e 19 iguais a 2) é aberto
/// como diário clássico, **ignorando** o `-wal` que existir ao lado: o que o DJPro grava nunca
/// tem WAL, e o que o Rekordbox deixa num pendrive dele não é o que o DJPro abre (spec §14.2.8).
///
/// # Errors
///
/// Se o SQLite não abrir a imagem ou faltar alguma tabela.
pub fn read_plain_image(mut plain: Vec<u8>) -> Result<ExportLibrary, BuildError> {
    if plain.len() > 19 {
        plain[18] = 1;
        plain[19] = 1;
    }
    let conn = open_image(&plain)?;
    Ok(read_library(&conn)?)
}

fn text(r: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<String> {
    Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default())
}

fn num(r: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<i64> {
    Ok(r.get::<_, Option<i64>>(i)?.unwrap_or(0))
}

fn read_tracks(conn: &Connection) -> rusqlite::Result<Vec<ExportTrack>> {
    let mut stmt = conn.prepare(
        "SELECT c.content_id, c.title, ar.name, al.name, g.name, l.name, k.name, c.path, \
         c.analysisDataFilePath, c.djComment, c.bpmx100, c.length, c.releaseYear, c.bitrate, \
         c.samplingRate, c.bitDepth, c.fileSize, c.trackNo, c.discNo, c.djPlayCount, c.rating, \
         c.color_id, c.dateAdded, c.dateCreated, c.releaseDate, c.isrc, i.path, c.isHotCueAutoLoadOn \
         FROM content c \
         LEFT JOIN artist ar ON ar.artist_id = c.artist_id_artist \
         LEFT JOIN album al ON al.album_id = c.album_id \
         LEFT JOIN genre g ON g.genre_id = c.genre_id \
         LEFT JOIN label l ON l.label_id = c.label_id \
         LEFT JOIN key k ON k.key_id = c.key_id \
         LEFT JOIN image i ON i.image_id = c.image_id \
         ORDER BY c.content_id",
    )?;
    let mut tracks = stmt
        .query_map([], |r| {
            Ok(ExportTrack {
                id: u32::try_from(num(r, 0)?).unwrap_or(0),
                title: text(r, 1)?,
                artist: text(r, 2)?,
                album: text(r, 3)?,
                genre: text(r, 4)?,
                label: text(r, 5)?,
                key: r.get::<_, Option<String>>(6)?,
                file_path: text(r, 7)?,
                analyze_path: text(r, 8)?,
                comment: text(r, 9)?,
                tempo_x100: u32::try_from(num(r, 10)?).unwrap_or(0),
                duration_secs: u16::try_from(num(r, 11)?).unwrap_or(0),
                year: u16::try_from(num(r, 12)?).unwrap_or(0),
                bitrate: u32::try_from(num(r, 13)?).unwrap_or(0),
                sample_rate: u32::try_from(num(r, 14)?).unwrap_or(0),
                sample_depth: u16::try_from(num(r, 15)?).unwrap_or(0),
                file_size: u32::try_from(num(r, 16)?).unwrap_or(0),
                track_number: u32::try_from(num(r, 17)?).unwrap_or(0),
                disc_number: u16::try_from(num(r, 18)?).unwrap_or(0),
                play_count: u16::try_from(num(r, 19)?).unwrap_or(0),
                rating: u8::try_from(num(r, 20)?).unwrap_or(0),
                color_id: u8::try_from(num(r, 21)?).unwrap_or(0),
                date_added: text(r, 22)?,
                date_created: text(r, 23)?,
                release_date: text(r, 24)?,
                isrc: text(r, 25)?,
                artwork_path: r.get::<_, Option<String>>(26)?,
                hot_cue_auto_load: num(r, 27)? != 0,
                ..ExportTrack::default()
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut cue_stmt = conn.prepare(
        "SELECT kind, colorTableIndex, cueComment, beatLoopNumerator, beatLoopDenominator, inUsec, outUsec \
         FROM cue WHERE content_id = ?1 ORDER BY cue_id",
    )?;
    for t in &mut tracks {
        t.cues = cue_stmt
            .query_map([i64::from(t.id)], |r| {
                let out_us = r.get::<_, Option<i64>>(6)?.unwrap_or(-1);
                Ok(Cue {
                    slot: slot_of_kind(r.get::<_, i64>(0)?).unwrap_or(0),
                    start_ms: u32::try_from(num(r, 5)? / 1000).unwrap_or(0),
                    end_ms: (out_us >= 0).then(|| u32::try_from(out_us / 1000).unwrap_or(0)),
                    color: r
                        .get::<_, Option<i64>>(1)?
                        .and_then(|c| u8::try_from(c).ok())
                        .map(|c| (c, [0, 0, 0])),
                    beat_loop: (
                        u16::try_from(num(r, 3)?).unwrap_or(0),
                        u16::try_from(num(r, 4)?).unwrap_or(0),
                    ),
                    comment: text(r, 2)?,
                    ..Cue::default()
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
    }
    Ok(tracks)
}

fn read_playlists(conn: &Connection) -> rusqlite::Result<Vec<ExportPlaylist>> {
    let mut stmt = conn.prepare(
        "SELECT playlist_id, name, attribute, playlist_id_parent FROM playlist \
         ORDER BY playlist_id_parent, sequenceNo",
    )?;
    let mut playlists = stmt
        .query_map([], |r| {
            Ok(ExportPlaylist {
                id: u32::try_from(num(r, 0)?).unwrap_or(0),
                name: text(r, 1)?,
                is_folder: num(r, 2)? != 0,
                parent_id: u32::try_from(num(r, 3)?).unwrap_or(0),
                track_ids: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut content = conn.prepare(
        "SELECT content_id FROM playlist_content WHERE playlist_id = ?1 ORDER BY sequenceNo",
    )?;
    for p in &mut playlists {
        p.track_ids = content
            .query_map([i64::from(p.id)], |r| {
                Ok(u32::try_from(num(r, 0)?).unwrap_or(0))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
    }
    Ok(playlists)
}

fn read_library(conn: &Connection) -> rusqlite::Result<ExportLibrary> {
    let (device_name, created_date): (String, String) = conn.query_row(
        "SELECT deviceName, createdDate FROM property LIMIT 1",
        [],
        |r| Ok((text(r, 0)?, text(r, 1)?)),
    )?;
    let master_db_id = conn
        .query_row("SELECT masterDbId FROM content LIMIT 1", [], |r| {
            r.get::<_, Option<i64>>(0)
        })
        .optional()?
        .flatten()
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    Ok(ExportLibrary {
        device_name,
        created_date,
        master_db_id,
        tracks: read_tracks(conn)?,
        playlists: read_playlists(conn)?,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn faixa(id: u32, titulo: &str) -> ExportTrack {
        ExportTrack {
            id,
            title: titulo.into(),
            artist: "Ana".into(),
            album: "Disco".into(),
            genre: "House".into(),
            key: Some("Am".into()),
            file_path: format!("/Contents/Ana/{titulo}.flac"),
            analyze_path: format!("/PIONEER/USBANLZ/P001/{id:08X}/ANLZ0000.DAT"),
            tempo_x100: 12_800,
            duration_secs: 200,
            sample_rate: 44_100,
            sample_depth: 16,
            bitrate: 320,
            date_added: "2026-12-06".into(),
            hot_cue_auto_load: true,
            artwork_path: Some("/PIONEER/Artwork/00001/a1.jpg".into()),
            ..ExportTrack::default()
        }
    }

    fn biblioteca() -> ExportLibrary {
        let mut a = faixa(1, "Um");
        a.cues = vec![
            Cue {
                slot: 1,
                start_ms: 1500,
                comment: "Drop".into(),
                color: Some((46, [0, 0, 0])),
                ..Cue::default()
            },
            Cue {
                slot: 5,
                start_ms: 60_000,
                end_ms: Some(62_000),
                beat_loop: (4, 1),
                ..Cue::default()
            },
            Cue {
                slot: 0,
                start_ms: 100,
                ..Cue::default()
            },
        ];
        ExportLibrary {
            device_name: "DJPRO".into(),
            created_date: "2026-12-06".into(),
            master_db_id: 0x1234_5678,
            tracks: vec![a, faixa(2, "Dois")],
            playlists: vec![
                ExportPlaylist {
                    id: 1,
                    parent_id: 0,
                    name: "Pasta".into(),
                    is_folder: true,
                    track_ids: vec![],
                },
                ExportPlaylist {
                    id: 2,
                    parent_id: 1,
                    name: "Pista".into(),
                    is_folder: false,
                    track_ids: vec![2, 1],
                },
            ],
        }
    }

    #[test]
    fn a_imagem_vazia_declara_reserva_e_abre_no_sqlite() {
        let img = empty_image();
        assert_eq!(img[20], 80);
        let conn = open_image(&img).unwrap();
        conn.execute("CREATE TABLE t(a)", []).unwrap();
        conn.execute("INSERT INTO t VALUES (1)", []).unwrap();
    }

    #[test]
    fn a_imagem_montada_mantem_a_reserva_e_paginas_inteiras() {
        let img = build_plain_image(&biblioteca()).unwrap();
        assert_eq!(img.len() % PAGE_SIZE, 0);
        assert_eq!(img[20], 80);
        assert_eq!(&img[16..18], [0x10, 0x00]);
    }

    #[test]
    fn ida_e_volta_cifrada() {
        let lib = biblioteca();
        let bytes = build_export_library(&lib).unwrap();
        assert!(!sqlcipher::is_plain_sqlite(&bytes), "tem de sair cifrado");
        let lida = read_export_library(&bytes).unwrap();
        assert_eq!(lida.device_name, "DJPRO");
        assert_eq!(lida.master_db_id, 0x1234_5678);
        assert_eq!(lida.tracks.len(), 2);
        let t = &lida.tracks[0];
        assert_eq!(t.title, "Um");
        assert_eq!(t.artist, "Ana");
        assert_eq!(t.album, "Disco");
        assert_eq!(t.key.as_deref(), Some("Am"));
        assert_eq!(
            t.artwork_path.as_deref(),
            Some("/PIONEER/Artwork/00001/a1.jpg")
        );
        assert!(t.hot_cue_auto_load);
        let cues: Vec<_> = t
            .cues
            .iter()
            .map(|c| (c.slot, c.start_ms, c.end_ms))
            .collect();
        assert_eq!(
            cues,
            [(1, 1500, None), (5, 60_000, Some(62_000)), (0, 100, None)]
        );
        assert_eq!(t.cues[0].comment, "Drop");
        assert_eq!(t.cues[1].beat_loop, (4, 1));
        assert_eq!(lida.playlists.len(), 2);
        let pista = lida.playlists.iter().find(|p| p.id == 2).unwrap();
        assert_eq!(pista.parent_id, 1);
        assert_eq!(pista.track_ids, [2, 1]);
        assert!(lida.playlists.iter().find(|p| p.id == 1).unwrap().is_folder);
    }

    #[test]
    fn senha_errada_e_banco_adulterado_sao_recusados() {
        let bytes = build_export_library(&biblioteca()).unwrap();
        assert_eq!(
            sqlcipher::decrypt_image(&bytes, b"outra senha").err(),
            Some(sqlcipher::CipherError::WrongKey)
        );
        let mut ruim = bytes.clone();
        let n = ruim.len();
        ruim[n - 100] ^= 0xff;
        assert!(read_export_library(&ruim).is_err());
    }

    #[test]
    fn rejeita_biblioteca_invalida() {
        let mut lib = biblioteca();
        lib.created_date = "ontem".into();
        assert_eq!(build_plain_image(&lib), Err(BuildError::BadDate));
        let mut lib = biblioteca();
        lib.tracks[0].key = Some("H".into());
        assert_eq!(
            build_plain_image(&lib),
            Err(BuildError::UnknownKey("H".into()))
        );
    }

    #[test]
    fn kinds_dos_cues() {
        assert_eq!(db_kind(0), 0);
        assert_eq!(db_kind(3), 3);
        assert_eq!(db_kind(4), 5, "hot cue D é o kind 5");
        assert_eq!(db_kind(16), 17);
        for slot in 0..=16 {
            assert_eq!(slot_of_kind(db_kind(slot)), Some(slot));
        }
        assert_eq!(slot_of_kind(4), Some(0), "loop ativo da memória");
        assert_eq!(slot_of_kind(18), None);
    }
}
