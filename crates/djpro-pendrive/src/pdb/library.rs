//! Montar um `export.pdb` completo a partir de uma biblioteca em memória.
//!
//! [`ExportLibrary`] descreve o que o DJPro quer no pendrive (faixas, playlists) em termos de
//! texto e números; [`build_export_pdb`] resolve artistas, álbuns, gêneros, gravadoras e tons em
//! ids, codifica todas as tabelas e devolve os bytes do arquivo. [`read_export_pdb`] faz o
//! caminho contrário, para conferir o que foi gravado (e para o Pendrive DJPro ler a própria
//! biblioteca de volta).

use std::collections::BTreeMap;

use super::PdbError;
use super::file::{FileBuilder, PdbFile};
use super::reference;
use super::rows::{
    self, Album, Artist, Color, DB_VERSION, Key, Named, PlaylistEntry, PlaylistNode, Property,
    Track, slot, table,
};
pub use crate::model::{
    BuildError, COLORS, CONTENT_LINK, ExportLibrary, ExportPlaylist, ExportTrack, KEYS, validate,
};

/// Gera ids sequenciais, a partir de 1, para textos distintos (o texto vazio não ganha id).
#[derive(Debug, Default)]
struct Ids {
    ids: BTreeMap<String, u32>,
    order: Vec<String>,
}

impl Ids {
    fn get(&mut self, text: &str) -> u32 {
        if text.is_empty() {
            return 0;
        }
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        self.order.push(text.to_owned());
        let id = u32::try_from(self.order.len()).unwrap_or(u32::MAX);
        self.ids.insert(text.to_owned(), id);
        id
    }
}

/// Faixas codificadas e as entidades (artistas, álbuns…) que elas citam.
#[derive(Debug, Default)]
struct Encoded {
    track_rows: Vec<Vec<u8>>,
    artists: Ids,
    /// (id, artista, nome), na ordem em que apareceram.
    albums: Vec<(u32, u32, String)>,
    genres: Ids,
    labels: Ids,
    artworks: Ids,
}

fn encode_tracks(lib: &ExportLibrary) -> Result<Encoded, BuildError> {
    let mut enc = Encoded::default();
    let mut album_ids = BTreeMap::<(u32, String), u32>::new();
    for t in &lib.tracks {
        let artist_id = enc.artists.get(&t.artist);
        let album_id = if t.album.is_empty() {
            0
        } else {
            let next = u32::try_from(album_ids.len() + 1).unwrap_or(u32::MAX);
            let id = *album_ids
                .entry((artist_id, t.album.clone()))
                .or_insert(next);
            if id == next {
                enc.albums.push((id, artist_id, t.album.clone()));
            }
            id
        };
        let key_id = match &t.key {
            None => 0,
            Some(k) => KEYS
                .iter()
                .find(|(name, _)| name == k)
                .map(|&(_, id)| id)
                .ok_or_else(|| BuildError::UnknownKey(k.clone()))?,
        };
        let filename = t
            .file_path
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned();
        let mut track = Track {
            content_link: CONTENT_LINK,
            sample_rate: t.sample_rate,
            file_size: t.file_size,
            master_content_id: t.id,
            master_db_id: lib.master_db_id,
            artwork_id: t.artwork_path.as_deref().map_or(0, |p| enc.artworks.get(p)),
            key_id,
            label_id: enc.labels.get(&t.label),
            bitrate: t.bitrate,
            track_number: t.track_number,
            tempo_x100: t.tempo_x100,
            genre_id: enc.genres.get(&t.genre),
            album_id,
            artist_id,
            id: t.id,
            disc_number: t.disc_number,
            play_count: t.play_count,
            year: t.year,
            sample_depth: t.sample_depth,
            duration_secs: t.duration_secs,
            color_id: t.color_id,
            rating: t.rating,
            file_type: rows::audio_file_type(&filename),
            ..Track::default()
        };
        track.text[slot::ISRC].clone_from(&t.isrc);
        track.text[slot::HOT_CUE_AUTO_LOAD] = if t.hot_cue_auto_load { "ON" } else { "" }.into();
        track.text[slot::DATE_CREATED].clone_from(&t.date_created);
        track.text[slot::RELEASE_DATE].clone_from(&t.release_date);
        track.text[slot::MIX_NAME].clone_from(&t.mix_name);
        track.text[slot::ANALYZE_PATH].clone_from(&t.analyze_path);
        track.text[slot::DATE_ADDED].clone_from(&t.date_added);
        track.text[slot::COMMENT].clone_from(&t.comment);
        track.text[slot::TITLE].clone_from(&t.title);
        track.text[slot::FILENAME] = filename;
        track.text[slot::FILE_PATH].clone_from(&t.file_path);
        enc.track_rows.push(rows::encode_track(&track));
    }
    Ok(enc)
}

/// Linhas `id + texto` de gêneros, gravadoras e capas.
fn named_rows(ids: &Ids) -> Vec<Vec<u8>> {
    ids.order
        .iter()
        .zip(1_u32..)
        .map(|(text, id)| {
            rows::encode_named(&Named {
                id,
                text: text.clone(),
            })
        })
        .collect()
}

fn playlist_rows(lib: &ExportLibrary) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let tree = lib
        .playlists
        .iter()
        .zip(0_u32..)
        .map(|(p, sort_order)| {
            rows::encode_playlist_node(&PlaylistNode {
                id: p.id,
                parent_id: p.parent_id,
                sort_order,
                is_folder: p.is_folder,
                name: p.name.clone(),
            })
        })
        .collect();
    let entries = lib
        .playlists
        .iter()
        .flat_map(|p| {
            p.track_ids.iter().zip(1_u32..).map(|(&track_id, n)| {
                rows::encode_playlist_entry(PlaylistEntry {
                    entry_index: n,
                    track_id,
                    playlist_id: p.id,
                })
            })
        })
        .collect();
    (tree, entries)
}

/// Monta o `export.pdb`.
///
/// # Errors
///
/// Se houver faixa sem id ou repetida, playlist citando faixa inexistente, data mal formada,
/// tom que o Rekordbox não conhece ou linha maior que uma página.
pub fn build_export_pdb(lib: &ExportLibrary) -> Result<Vec<u8>, BuildError> {
    validate(lib)?;
    let property = Property {
        device_name: lib.device_name.clone(),
        db_version: DB_VERSION.to_owned(),
        contents: u32::try_from(lib.tracks.len()).unwrap_or(u32::MAX),
        created_date: lib.created_date.clone(),
        background_color: 0,
    };
    let property_row = rows::encode_property(&property).ok_or(BuildError::BadDate)?;
    let enc = encode_tracks(lib)?;
    let (tree_rows, entry_rows) = playlist_rows(lib);

    let artist_rows = enc
        .artists
        .order
        .iter()
        .zip(1_u32..)
        .map(|(name, id)| {
            rows::encode_artist(&Artist {
                id,
                name: name.clone(),
            })
        })
        .collect();
    let album_rows = enc
        .albums
        .iter()
        .map(|(id, artist_id, name)| {
            rows::encode_album(&Album {
                id: *id,
                artist_id: *artist_id,
                name: name.clone(),
            })
        })
        .collect();
    let key_rows = KEYS
        .iter()
        .map(|&(name, id)| {
            rows::encode_key(&Key {
                id,
                name: name.to_owned(),
            })
        })
        .collect();
    let color_rows = (1_u16..)
        .zip(COLORS)
        .map(|(id, name)| {
            rows::encode_color(&Color {
                id,
                name: name.to_owned(),
            })
        })
        .collect();
    let fixed = |r: &[&[u8]]| r.iter().map(|x| x.to_vec()).collect::<Vec<_>>();

    // Ordem das tabelas no cabeçalho, como o Rekordbox escreve; `true` = a linha guarda o
    // próprio índice na página.
    let tables: [(u32, Vec<Vec<u8>>, bool); 20] = [
        (table::TRACKS, enc.track_rows.clone(), true),
        (table::GENRES, named_rows(&enc.genres), false),
        (table::ARTISTS, artist_rows, true),
        (table::ALBUMS, album_rows, true),
        (table::LABELS, named_rows(&enc.labels), false),
        (table::KEYS, key_rows, false),
        (table::COLORS, color_rows, false),
        (table::PLAYLIST_TREE, tree_rows, false),
        (table::PLAYLIST_ENTRIES, entry_rows, false),
        (9, Vec::new(), false),
        (10, Vec::new(), false),
        (11, Vec::new(), false),
        (12, Vec::new(), false),
        (table::ARTWORK, named_rows(&enc.artworks), false),
        (14, Vec::new(), false),
        (15, Vec::new(), false),
        (table::COLUMNS, fixed(reference::COLUMNS), false),
        (table::CATEGORIES, fixed(reference::CATEGORIES), false),
        (table::SORTS, fixed(reference::SORTS), false),
        (table::PROPERTY, vec![property_row], true),
    ];
    let mut file = FileBuilder::default();
    for (page_type, rows, numbered) in &tables {
        if let Some(r) = rows.iter().find(|r| r.len() > super::file::max_row_len()) {
            return Err(BuildError::RowTooLong(r.len()));
        }
        if *numbered {
            file.add_table(*page_type, rows, rows::set_index_shift);
        } else {
            file.add_table(*page_type, rows, |_: &mut [u8], _| {});
        }
    }
    Ok(file.finish())
}

/// O que se lê de volta de um `export.pdb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadLibrary {
    pub property: Property,
    pub tracks: Vec<Track>,
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub genres: Vec<Named>,
    pub labels: Vec<Named>,
    pub keys: Vec<Key>,
    pub artwork: Vec<Named>,
    pub playlists: Vec<PlaylistNode>,
    pub entries: Vec<PlaylistEntry>,
}

/// Lê um `export.pdb`.
///
/// # Errors
///
/// Se o arquivo ou alguma linha estiver malformada, ou faltar a tabela de propriedades.
pub fn read_export_pdb(bytes: &[u8]) -> Result<ReadLibrary, PdbError> {
    let file = PdbFile::parse(bytes)?;
    let rows_of = |t: u32| file.table(t).map_or(&[][..], |t| t.rows.as_slice());
    let property = rows_of(table::PROPERTY)
        .last()
        .ok_or(PdbError::BadRow {
            table: table::PROPERTY,
            motivo: "sem linha de propriedades",
        })
        .and_then(|r| rows::decode_property(r))?;
    Ok(ReadLibrary {
        property,
        tracks: rows_of(table::TRACKS)
            .iter()
            .map(|r| rows::decode_track(r))
            .collect::<Result<_, _>>()?,
        artists: rows_of(table::ARTISTS)
            .iter()
            .map(|r| rows::decode_artist(r))
            .collect::<Result<_, _>>()?,
        albums: rows_of(table::ALBUMS)
            .iter()
            .map(|r| rows::decode_album(r))
            .collect::<Result<_, _>>()?,
        genres: rows_of(table::GENRES)
            .iter()
            .map(|r| rows::decode_named(r))
            .collect::<Result<_, _>>()?,
        labels: rows_of(table::LABELS)
            .iter()
            .map(|r| rows::decode_named(r))
            .collect::<Result<_, _>>()?,
        keys: rows_of(table::KEYS)
            .iter()
            .map(|r| rows::decode_key(r))
            .collect::<Result<_, _>>()?,
        artwork: rows_of(table::ARTWORK)
            .iter()
            .map(|r| rows::decode_named(r))
            .collect::<Result<_, _>>()?,
        playlists: rows_of(table::PLAYLIST_TREE)
            .iter()
            .map(|r| rows::decode_playlist_node(r))
            .collect::<Result<_, _>>()?,
        entries: rows_of(table::PLAYLIST_ENTRIES)
            .iter()
            .map(|r| rows::decode_playlist_entry(r))
            .collect::<Result<_, _>>()?,
    })
}

impl ReadLibrary {
    /// A mesma biblioteca em termos de texto (ids resolvidos para nomes), pronta para ser
    /// montada de novo por [`build_export_pdb`]. Campos que [`ExportTrack`] não tem
    /// (compositor, remixer…) não passam.
    #[must_use]
    pub fn to_export_library(&self) -> ExportLibrary {
        let name_of = |list: &[Named], id: u32| {
            list.iter()
                .find(|n| n.id == id)
                .map(|n| n.text.clone())
                .unwrap_or_default()
        };
        let tracks = self
            .tracks
            .iter()
            .map(|t| ExportTrack {
                id: t.id,
                title: t.title().to_owned(),
                artist: self
                    .artists
                    .iter()
                    .find(|a| a.id == t.artist_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
                album: self
                    .albums
                    .iter()
                    .find(|a| a.id == t.album_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
                genre: name_of(&self.genres, t.genre_id),
                label: name_of(&self.labels, t.label_id),
                key: self
                    .keys
                    .iter()
                    .find(|k| k.id == t.key_id)
                    .map(|k| k.name.clone()),
                file_path: t.file_path().to_owned(),
                analyze_path: t.analyze_path().to_owned(),
                comment: t.text[slot::COMMENT].clone(),
                tempo_x100: t.tempo_x100,
                duration_secs: t.duration_secs,
                year: t.year,
                bitrate: t.bitrate,
                sample_rate: t.sample_rate,
                sample_depth: t.sample_depth,
                file_size: t.file_size,
                track_number: t.track_number,
                disc_number: t.disc_number,
                play_count: t.play_count,
                rating: t.rating,
                color_id: t.color_id,
                date_added: t.text[slot::DATE_ADDED].clone(),
                date_created: t.text[slot::DATE_CREATED].clone(),
                release_date: t.text[slot::RELEASE_DATE].clone(),
                mix_name: t.text[slot::MIX_NAME].clone(),
                isrc: t.text[slot::ISRC].clone(),
                artwork_path: Some(name_of(&self.artwork, t.artwork_id)).filter(|p| !p.is_empty()),
                hot_cue_auto_load: t.text[slot::HOT_CUE_AUTO_LOAD] == "ON",
                // Os cues não ficam no `export.pdb`, só nos ANLZ e no `exportLibrary.db`.
                cues: Vec::new(),
            })
            .collect();
        let mut playlists: Vec<(u32, ExportPlaylist)> = self
            .playlists
            .iter()
            .map(|n| {
                let mut entries: Vec<&PlaylistEntry> = self
                    .entries
                    .iter()
                    .filter(|e| e.playlist_id == n.id)
                    .collect();
                entries.sort_by_key(|e| e.entry_index);
                (
                    n.sort_order,
                    ExportPlaylist {
                        id: n.id,
                        parent_id: n.parent_id,
                        name: n.name.clone(),
                        is_folder: n.is_folder,
                        track_ids: entries.iter().map(|e| e.track_id).collect(),
                    },
                )
            })
            .collect();
        playlists.sort_by_key(|(order, _)| *order);
        ExportLibrary {
            device_name: self.property.device_name.clone(),
            created_date: self.property.created_date.clone(),
            master_db_id: self.tracks.first().map_or(0, |t| t.master_db_id),
            tracks,
            playlists: playlists.into_iter().map(|(_, p)| p).collect(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn faixa(id: u32, titulo: &str, artista: &str, album: &str) -> ExportTrack {
        ExportTrack {
            id,
            title: titulo.into(),
            artist: artista.into(),
            album: album.into(),
            genre: "House".into(),
            key: Some("Am".into()),
            file_path: format!("/Contents/{artista}/{titulo}.mp3"),
            analyze_path: format!("/PIONEER/USBANLZ/P001/{id:08X}/ANLZ0000.DAT"),
            tempo_x100: 12_800,
            duration_secs: 200,
            sample_rate: 44_100,
            bitrate: 320,
            date_added: "2026-12-06".into(),
            hot_cue_auto_load: true,
            ..ExportTrack::default()
        }
    }

    fn biblioteca() -> ExportLibrary {
        ExportLibrary {
            device_name: "DJPRO".into(),
            created_date: "2026-12-06".into(),
            master_db_id: 0x1234_5678,
            tracks: vec![
                faixa(1, "Um", "Ana", "Disco"),
                faixa(2, "Dois", "Ana", "Disco"),
                faixa(3, "Três", "Zé", ""),
            ],
            playlists: vec![
                ExportPlaylist {
                    id: 1,
                    parent_id: 0,
                    name: "Pista".into(),
                    is_folder: false,
                    track_ids: vec![3, 1],
                },
                ExportPlaylist {
                    id: 2,
                    parent_id: 0,
                    name: "Vazia".into(),
                    is_folder: false,
                    track_ids: vec![],
                },
            ],
        }
    }

    #[test]
    fn biblioteca_ida_e_volta() {
        let bytes = build_export_pdb(&biblioteca()).unwrap();
        let lida = read_export_pdb(&bytes).unwrap();
        assert_eq!(lida.property.device_name, "DJPRO");
        assert_eq!(lida.property.contents, 3);
        assert_eq!(lida.tracks.len(), 3);
        assert_eq!(lida.artists.len(), 2);
        assert_eq!(lida.albums.len(), 1, "Ana/Disco aparece uma vez só");
        assert_eq!(lida.genres.len(), 1);
        assert_eq!(lida.keys.len(), 24);
        let t = &lida.tracks[0];
        assert_eq!(t.title(), "Um");
        assert_eq!(t.file_path(), "/Contents/Ana/Um.mp3");
        assert_eq!(t.master_db_id, 0x1234_5678);
        assert_eq!(t.key_id, 17, "Am");
        assert_eq!(t.file_type, 1);
        assert_eq!(lida.tracks[2].album_id, 0);
        // A playlist guarda a ordem, a partir de 1.
        let pista: Vec<_> = lida.entries.iter().filter(|e| e.playlist_id == 1).collect();
        assert_eq!(
            pista
                .iter()
                .map(|e| (e.entry_index, e.track_id))
                .collect::<Vec<_>>(),
            [(1, 3), (2, 1)]
        );
    }

    #[test]
    fn muitas_faixas_passam_de_uma_pagina() {
        let mut lib = biblioteca();
        lib.tracks = (1..=700)
            .map(|i| {
                faixa(
                    i,
                    &format!("Faixa {i}"),
                    &format!("Artista {}", i % 37),
                    "A",
                )
            })
            .collect();
        lib.playlists = vec![ExportPlaylist {
            id: 1,
            parent_id: 0,
            name: "Tudo".into(),
            is_folder: false,
            track_ids: (1..=700).collect(),
        }];
        let lida = read_export_pdb(&build_export_pdb(&lib).unwrap()).unwrap();
        assert_eq!(lida.tracks.len(), 700);
        assert_eq!(lida.entries.len(), 700);
        assert_eq!(lida.artists.len(), 37);
    }

    #[test]
    fn recusa_entradas_invalidas() {
        let mut lib = biblioteca();
        lib.tracks[1].id = 1;
        assert_eq!(build_export_pdb(&lib), Err(BuildError::DuplicateTrack(1)));
        let mut lib = biblioteca();
        lib.playlists[0].track_ids.push(99);
        assert_eq!(
            build_export_pdb(&lib),
            Err(BuildError::UnknownTrack {
                playlist: 1,
                track: 99
            })
        );
        let mut lib = biblioteca();
        lib.tracks[0].key = Some("H".into());
        assert_eq!(
            build_export_pdb(&lib),
            Err(BuildError::UnknownKey("H".into()))
        );
        let mut lib = biblioteca();
        lib.created_date = "ontem".into();
        assert_eq!(build_export_pdb(&lib), Err(BuildError::BadDate));
        let mut lib = biblioteca();
        lib.tracks[0].id = 0;
        assert_eq!(build_export_pdb(&lib), Err(BuildError::ZeroTrackId));
    }
}
