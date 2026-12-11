//! Compõe a pasta de um Pendrive DJPro: caminhos dos áudios, arquivos de análise e os dois bancos.
//!
//! Continua sem tocar em disco: devolve **o que gravar** ([`ComposedFile`]) e **o que copiar**
//! ([`AudioCopy`]); quem chama (que decide qual pasta pode ser escrita, faz o backup e registra no
//! histórico, spec §14.2.8) executa. Os caminhos são relativos à raiz do volume, sem barra inicial,
//! já seguros para FAT32/exFAT.
//!
//! O que é gerado:
//!
//! - `PIONEER/rekordbox/export.pdb` e `PIONEER/rekordbox/exportLibrary.db` (os dois formatos juntos);
//! - `PIONEER/USBANLZ/P###/XXXXXXXX/ANLZ0000.DAT|EXT|2EX` de cada faixa (`ANLZ0001` quando duas
//!   faixas caem na mesma pasta);
//! - a lista de cópias de áudio para `Contents/<Artista>/<arquivo>`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::analysis::{AnalysisFiles, TrackAnalysis};
use crate::analysis_path::analysis_dir;
use crate::anlz::BeatGrid;
use crate::artwork::{ArtworkImages, medium_path, small_path};
use crate::model::{BuildError, ExportLibrary, ExportPlaylist, ExportTrack};
use crate::onelibrary::db::build_export_library;
use crate::pdb::ext::{ExtError, MyTags, build_export_ext_pdb};
use crate::pdb::library::build_export_pdb;
use crate::waveform::Waveforms;

/// Raiz dos arquivos do player no volume.
const ROOT: &str = "PIONEER";
/// Pasta dos áudios copiados.
const CONTENTS: &str = "Contents";
/// Pasta do artista quando a faixa não tem artista.
const UNKNOWN_ARTIST: &str = "Unknown Artist";
/// Limite de um componente de caminho (FAT32/exFAT guardam até 255 unidades UTF-16).
const MAX_COMPONENT: usize = 120;

/// Uma faixa e tudo que a análise dela precisa.
#[derive(Debug, Clone)]
pub struct ComposeTrack {
    /// Metadados. `file_path` e `analyze_path` são **preenchidos** pelo compositor (o valor
    /// recebido é ignorado); `file_size` vem de quem chama.
    pub meta: ExportTrack,
    /// Onde o áudio está hoje (só para a lista de cópias; nada é lido aqui).
    pub source: PathBuf,
    pub grid: BeatGrid,
    pub waveforms: Waveforms,
    /// Total de amostras de um MP3 de taxa constante (veja [`crate::mp3`]).
    pub mp3_samples: Option<u32>,
    /// Capa já reduzida (80×80 e 240×240); `None` = faixa sem capa (continua válida).
    pub artwork: Option<ArtworkImages>,
}

/// Tudo que descreve o pendrive a compor.
#[derive(Debug, Clone)]
pub struct ComposeInput {
    pub device_name: String,
    /// `AAAA-MM-DD`.
    pub created_date: String,
    pub master_db_id: u32,
    pub tracks: Vec<ComposeTrack>,
    pub playlists: Vec<ExportPlaylist>,
    /// Caminhos que já existem no pendrive e **não** são do DJPro (relativos à raiz do volume, com
    /// `/`). Nenhum áudio usa um deles: a faixa entra com o sufixo ` (2)` e a troca aparece em
    /// [`Composed::renamed`].
    pub reserved_paths: Vec<String>,
    /// Raiz do pendrive de destino no computador (já canônica, como as `source`). Um áudio que já
    /// está dentro dela **não é copiado**: os bancos apontam para onde ele está (caminho relativo à
    /// raiz). Veja [`in_place_path`] para o que impede isso. `None` copia tudo.
    pub volume_root: Option<PathBuf>,
}

/// Um arquivo a gravar, com os bytes prontos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedFile {
    /// Relativo à raiz do volume, com `/`, sem barra inicial.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Um áudio a copiar para o pendrive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioCopy {
    pub from: PathBuf,
    /// Relativo à raiz do volume, com `/`, sem barra inicial.
    pub to: String,
}

/// O resultado da composição.
#[derive(Debug, Clone)]
pub struct Composed {
    pub files: Vec<ComposedFile>,
    pub audio_copies: Vec<AudioCopy>,
    /// A biblioteca já com os caminhos finais, como foi gravada nos dois bancos.
    pub library: ExportLibrary,
    /// Áudios que mudaram de nome porque o caminho desejado já existe no pendrive e não é do DJPro.
    pub renamed: Vec<RenamedAudio>,
    /// Áudios que já estavam no pendrive e foram apenas apontados, sem cópia (relativos à raiz,
    /// com `/`, sem barra inicial).
    pub in_place: Vec<String>,
    /// Quantas capas distintas foram gravadas (faixas com a mesma imagem dividem uma só).
    pub artwork_count: usize,
}

/// Um áudio que ganhou outro nome por colidir com um arquivo que não é do DJPro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedAudio {
    /// O caminho que a faixa teria (relativo à raiz, com `/`).
    pub wanted: String,
    /// O caminho que ela passou a usar.
    pub actual: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ComposeError {
    #[error("a faixa {0} não tem nome de arquivo de áudio")]
    NoFileName(u32),
    #[error(transparent)]
    Build(#[from] BuildError),
    #[error("My Tags: {0}")]
    MyTags(#[from] ExtError),
}

/// Compõe a pasta do pendrive.
///
/// # Errors
///
/// Se uma faixa não tem nome de arquivo ou se os bancos não puderem ser montados (ids repetidos,
/// playlist citando faixa inexistente, data mal formada, tom desconhecido…).
pub fn compose(input: &ComposeInput) -> Result<Composed, ComposeError> {
    let reserved: BTreeSet<String> = input
        .reserved_paths
        .iter()
        .map(|p| format!("/{}", p.trim_start_matches('/')).to_lowercase())
        .collect();
    let mut taken_audio = BTreeSet::new();
    let mut renamed = Vec::new();
    let mut taken_dirs: BTreeSet<String> = BTreeSet::new();
    let mut tracks = Vec::with_capacity(input.tracks.len());
    let mut files = Vec::new();
    let mut audio_copies = Vec::new();
    let mut in_place = Vec::new();
    // Capas já numeradas, pelo hash da imagem de entrada (uma por álbum, na prática).
    let mut artworks: BTreeMap<[u8; 32], String> = BTreeMap::new();

    // Faixas que já estão no pendrive: o caminho é o de onde estão e vale para todas, então
    // entram primeiro e nenhuma cópia cai em cima delas.
    let placed: Vec<Option<String>> = input
        .tracks
        .iter()
        .map(|t| {
            let path = input
                .volume_root
                .as_deref()
                .and_then(|root| in_place_path(root, &t.source))?;
            // Duas faixas no mesmo arquivo (ou em nomes que só diferem em caixa) cairiam no mesmo
            // caminho: a primeira fica no lugar e as outras seguem o caminho normal.
            taken_audio.insert(path.to_lowercase()).then_some(path)
        })
        .collect();

    for (t, placed) in input.tracks.iter().zip(placed) {
        let (audio_path, wanted) = if let Some(path) = placed {
            in_place.push(path.trim_start_matches('/').to_owned());
            (path, None)
        } else {
            let (path, wanted) = audio_path(&t.meta, &t.source, &mut taken_audio, &reserved)?;
            audio_copies.push(AudioCopy {
                from: t.source.clone(),
                to: path.trim_start_matches('/').to_owned(),
            });
            (path, wanted)
        };
        if let Some(wanted) = wanted {
            renamed.push(RenamedAudio {
                wanted: wanted.trim_start_matches('/').to_owned(),
                actual: audio_path.trim_start_matches('/').to_owned(),
            });
        }
        let dir = analysis_dir(ROOT, &audio_path);
        // Duas faixas na mesma pasta: a segunda usa `ANLZ0001`.
        let stem = if taken_dirs.insert(dir.clone()) {
            "ANLZ0000"
        } else {
            "ANLZ0001"
        };
        let analyze_path = format!("{dir}/{stem}.DAT");

        let analysis = AnalysisFiles::build(&TrackAnalysis {
            audio_path: &audio_path,
            grid: &t.grid,
            cues: &t.meta.cues,
            waveforms: &t.waveforms,
            mp3_samples: t.mp3_samples,
        });
        for (ext, file) in [
            ("DAT", &analysis.dat),
            ("EXT", &analysis.ext),
            ("2EX", &analysis.ex2),
        ] {
            files.push(ComposedFile {
                path: format!("{}/{stem}.{ext}", dir.trim_start_matches('/')),
                bytes: file.build(),
            });
        }
        let mut meta = t.meta.clone();
        meta.file_path = audio_path;
        meta.analyze_path = analyze_path;
        meta.artwork_path = t
            .artwork
            .as_ref()
            .map(|art| place_artwork(art, &mut artworks, &mut files));
        tracks.push(meta);
    }

    let library = ExportLibrary {
        device_name: input.device_name.clone(),
        created_date: input.created_date.clone(),
        master_db_id: input.master_db_id,
        tracks,
        playlists: input.playlists.clone(),
    };
    files.push(ComposedFile {
        path: format!("{ROOT}/rekordbox/export.pdb"),
        bytes: build_export_pdb(&library)?,
    });
    files.push(ComposedFile {
        path: format!("{ROOT}/rekordbox/exportLibrary.db"),
        bytes: build_export_library(&library)?,
    });
    Ok(Composed {
        files,
        audio_copies,
        library,
        renamed,
        in_place,
        artwork_count: artworks.len(),
    })
}

/// Como [`compose`], mais o `PIONEER/rekordbox/exportExt.pdb` com as My Tags (issue #93).
///
/// O arquivo só é gerado se `my_tags` tiver conteúdo; vazio (ou `None`) devolve exatamente o
/// mesmo que [`compose`]. **Não validado em aparelho** (veja [`crate::pdb::ext`]).
///
/// # Errors
///
/// Os de [`compose`] e os de [`crate::pdb::ext::validate`] (como [`ComposeError::MyTags`]).
pub fn compose_with_my_tags(
    input: &ComposeInput,
    my_tags: Option<&MyTags>,
) -> Result<Composed, ComposeError> {
    let mut composed = compose(input)?;
    if let Some(tags) = my_tags.filter(|t| !t.is_empty()) {
        let ids = composed.library.tracks.iter().map(|t| t.id).collect();
        composed.files.push(ComposedFile {
            path: format!("{ROOT}/rekordbox/exportExt.pdb"),
            bytes: build_export_ext_pdb(tags, &ids)?,
        });
    }
    Ok(composed)
}

/// Caminho da capa no pendrive. A primeira vez que uma imagem aparece, as duas miniaturas entram
/// nos arquivos a gravar com o próximo número; as seguintes reaproveitam.
fn place_artwork(
    art: &ArtworkImages,
    placed: &mut BTreeMap<[u8; 32], String>,
    files: &mut Vec<ComposedFile>,
) -> String {
    let next = u32::try_from(placed.len() + 1).unwrap_or(u32::MAX);
    placed
        .entry(art.hash)
        .or_insert_with(|| {
            let path = small_path(next);
            files.push(ComposedFile {
                path: path.trim_start_matches('/').to_owned(),
                bytes: art.small.clone(),
            });
            files.push(ComposedFile {
                path: medium_path(&path).trim_start_matches('/').to_owned(),
                bytes: art.medium.clone(),
            });
            path
        })
        .clone()
}

/// Maior caminho (em unidades UTF-16) que o DJPro aponta no lugar. O Rekordbox não documenta o
/// limite dos aparelhos; acima disso o áudio é copiado para `Contents/`, que usa nomes curtos.
const MAX_IN_PLACE_PATH: usize = 240;

/// O caminho (`/Pasta/arquivo.mp3`, relativo à raiz do pendrive) de um áudio que **já está** no
/// pendrive, ou `None` se ele deve ser copiado.
///
/// Segue a regra do Rekordbox para manter um áudio onde está: nenhum componente com caractere que
/// o FAT não carrega, controle, ponto ou espaço no fim, nem nome reservado do Windows. Além disso,
/// ficam de fora o que é do DJPro e dos aparelhos (`PIONEER`, `.djpro`, arquivos ocultos da raiz) e
/// caminhos longos demais. Um áudio em `Contents/` (do próprio Rekordbox) vale como qualquer outro.
fn in_place_path(root: &std::path::Path, source: &std::path::Path) -> Option<String> {
    let rel = source.strip_prefix(root).ok()?;
    let mut out = String::new();
    for (i, part) in rel.components().enumerate() {
        let std::path::Component::Normal(part) = part else {
            return None;
        };
        let part = part.to_str()?;
        if i == 0 && (part.starts_with('.') || part.eq_ignore_ascii_case(ROOT)) {
            return None;
        }
        if !component_is_safe(part) {
            return None;
        }
        out.push('/');
        out.push_str(part);
    }
    // A própria raiz não é um áudio.
    if out.is_empty() || out.encode_utf16().count() > MAX_IN_PLACE_PATH {
        return None;
    }
    Some(out)
}

/// `true` se o componente já é um nome que o FAT/exFAT guarda sem mudar (o contrário de
/// [`safe_component`] ter de alterá-lo).
fn component_is_safe(part: &str) -> bool {
    !part.is_empty() && part.chars().count() <= 255 && safe_component_exact(part)
}

fn safe_component_exact(part: &str) -> bool {
    let bad_char = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    if part.chars().any(bad_char) || part.ends_with(['.', ' ']) || part.starts_with(' ') {
        return false;
    }
    let base = part.split('.').next().unwrap_or("").to_uppercase();
    !RESERVED.contains(&base.as_str())
}

/// `/Contents/<Artista>/<arquivo>`, sem colidir (nem em maiúsculas/minúsculas, como no FAT) com
/// outro já escolhido nem com um caminho `reserved` (de um arquivo que não é do DJPro).
///
/// Devolve também o caminho desejado quando ele estava reservado e o áudio teve de mudar de nome.
fn audio_path(
    meta: &ExportTrack,
    source: &std::path::Path,
    taken: &mut BTreeSet<String>,
    reserved: &BTreeSet<String>,
) -> Result<(String, Option<String>), ComposeError> {
    let name = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(ComposeError::NoFileName(meta.id))?;
    let artist = if meta.artist.trim().is_empty() {
        UNKNOWN_ARTIST.to_owned()
    } else {
        safe_component(&meta.artist)
    };
    let file = safe_file_name(name);
    let (stem, ext) = match file.rfind('.') {
        Some(i) if i > 0 => (&file[..i], &file[i..]),
        _ => (file.as_str(), ""),
    };
    let wanted = format!("/{CONTENTS}/{artist}/{file}");
    let mut candidate = wanted.clone();
    let mut n = 2;
    while reserved.contains(&candidate.to_lowercase()) || !taken.insert(candidate.to_lowercase()) {
        candidate = format!("/{CONTENTS}/{artist}/{stem} ({n}){ext}");
        n += 1;
    }
    let was_reserved = reserved.contains(&wanted.to_lowercase());
    Ok((candidate, was_reserved.then_some(wanted)))
}

/// Nomes que o Windows reserva (em qualquer extensão).
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Um componente de caminho seguro: sem caracteres proibidos, sem ponto ou espaço no fim, sem nome
/// reservado, curto o bastante.
fn safe_component(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let limited: String = cleaned.trim().chars().take(MAX_COMPONENT).collect();
    let mut out = limited.trim_end_matches(['.', ' ']).to_owned();
    if out.is_empty() {
        "_".clone_into(&mut out);
    }
    let base = out.split('.').next().unwrap_or("").to_uppercase();
    if RESERVED.contains(&base.as_str()) {
        out.insert(0, '_');
    }
    out
}

/// Nome de arquivo seguro, preservando a extensão quando o corte do tamanho a alcançaria.
fn safe_file_name(name: &str) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i <= 8 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let ext = safe_component(ext).trim_start_matches('_').to_owned();
    let stem = safe_component(stem);
    if ext.is_empty() {
        stem
    } else {
        let stem: String = stem.chars().take(MAX_COMPONENT).collect();
        format!("{stem}{ext}")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::anlz::Beat;
    use crate::cues::Cue;
    use crate::waveform::WaveformBuilder;

    fn waveforms() -> Waveforms {
        let mut b = WaveformBuilder::new(44100).unwrap();
        b.push(&vec![0.3; 44100 * 3]);
        b.finish().unwrap()
    }

    fn track(id: u32, artist: &str, source: &str) -> ComposeTrack {
        ComposeTrack {
            meta: ExportTrack {
                id,
                title: format!("Faixa {id}"),
                artist: artist.into(),
                tempo_x100: 13000,
                duration_secs: 3,
                sample_rate: 44100,
                cues: vec![Cue {
                    slot: 1,
                    start_ms: 500,
                    ..Cue::default()
                }],
                ..ExportTrack::default()
            },
            source: PathBuf::from(source),
            grid: BeatGrid {
                offset_ms: 0,
                beats: vec![Beat {
                    number: 1,
                    tempo_x100: 13000,
                    time_ms: 100,
                }],
            },
            waveforms: waveforms(),
            mp3_samples: Some(44100 * 3),
            artwork: None,
        }
    }

    fn input_with(tracks: Vec<ComposeTrack>) -> ComposeInput {
        let ids = tracks.iter().map(|t| t.meta.id).collect();
        ComposeInput {
            device_name: "DJPRO".into(),
            created_date: "2026-12-06".into(),
            master_db_id: 7,
            tracks,
            playlists: vec![ExportPlaylist {
                id: 1,
                parent_id: 0,
                name: "Lista".into(),
                is_folder: false,
                track_ids: ids,
            }],
            reserved_paths: Vec::new(),
            volume_root: None,
        }
    }

    fn art(seed: u8) -> ArtworkImages {
        ArtworkImages {
            hash: [seed; 32],
            small: vec![0xff, 0xd8, seed],
            medium: vec![0xff, 0xd8, seed, seed],
        }
    }

    #[test]
    fn capa_dividida_por_hash_e_gravada_nos_dois_bancos() {
        let mut a = track(1, "A", "/m/a.mp3");
        let mut b = track(2, "A", "/m/b.mp3");
        let mut c = track(3, "B", "/m/c.mp3");
        let d = track(4, "B", "/m/d.mp3");
        (a.artwork, b.artwork, c.artwork) = (Some(art(1)), Some(art(1)), Some(art(2)));
        let out = compose(&input_with(vec![a, b, c, d])).unwrap();
        assert_eq!(out.artwork_count, 2);
        let paths: Vec<_> = out
            .library
            .tracks
            .iter()
            .map(|t| t.artwork_path.clone())
            .collect();
        assert_eq!(paths[0].as_deref(), Some("/PIONEER/Artwork/00001/a1.jpg"));
        assert_eq!(paths[1], paths[0]);
        assert_eq!(paths[2].as_deref(), Some("/PIONEER/Artwork/00001/a2.jpg"));
        assert_eq!(paths[3], None, "faixa sem capa continua válida");
        let file = |p: &str| {
            out.files
                .iter()
                .find(|f| f.path == p)
                .map(|f| f.bytes.clone())
        };
        assert_eq!(
            file("PIONEER/Artwork/00001/a1.jpg"),
            Some(vec![0xff, 0xd8, 1])
        );
        assert_eq!(
            file("PIONEER/Artwork/00001/a1_m.jpg"),
            Some(vec![0xff, 0xd8, 1, 1])
        );
        assert!(file("PIONEER/Artwork/00001/a2_m.jpg").is_some());
        // Os dois bancos citam a capa (o do `export.pdb` e o do `exportLibrary.db`).
        let pdb = out
            .files
            .iter()
            .find(|f| f.path.ends_with("export.pdb"))
            .unwrap();
        let back = crate::pdb::library::read_export_pdb(&pdb.bytes)
            .unwrap()
            .to_export_library();
        assert_eq!(
            back.tracks[0].artwork_path.as_deref(),
            Some("/PIONEER/Artwork/00001/a1.jpg")
        );
    }

    #[test]
    fn my_tags_so_geram_arquivo_quando_ha_tags() {
        use crate::pdb::ext::{MyTag, MyTagCategory, read_export_ext_pdb};
        let input = input_with(vec![track(1, "A", "/m/a.mp3")]);
        let nenhum = |t: Option<&MyTags>| {
            compose_with_my_tags(&input, t)
                .unwrap()
                .files
                .iter()
                .any(|f| f.path.ends_with("exportExt.pdb"))
        };
        assert!(!nenhum(None));
        assert!(!nenhum(Some(&MyTags::default())));
        let tags = MyTags {
            categories: vec![MyTagCategory {
                id: 1,
                name: "Clima".into(),
                tags: vec![MyTag {
                    id: 2,
                    name: "Pico".into(),
                }],
            }],
            assignments: vec![(1, 2)],
        };
        let c = compose_with_my_tags(&input, Some(&tags)).unwrap();
        let f = c
            .files
            .iter()
            .find(|f| f.path == "PIONEER/rekordbox/exportExt.pdb")
            .unwrap();
        assert_eq!(read_export_ext_pdb(&f.bytes).unwrap(), tags);
        let ruim = MyTags {
            assignments: vec![(77, 2)],
            ..tags
        };
        assert!(matches!(
            compose_with_my_tags(&input, Some(&ruim)),
            Err(ComposeError::MyTags(_))
        ));
    }

    #[test]
    fn sem_nenhuma_capa_nao_cria_pasta_artwork() {
        let out = compose(&input_with(vec![track(1, "A", "/m/a.mp3")])).unwrap();
        assert_eq!(out.artwork_count, 0);
        assert!(out.files.iter().all(|f| !f.path.contains("Artwork")));
    }

    #[test]
    fn safe_names_for_fat() {
        assert_eq!(safe_component("AC/DC: Live?"), "AC_DC_ Live_");
        assert_eq!(safe_component("fim com ponto..."), "fim com ponto");
        assert_eq!(safe_component("CON"), "_CON");
        assert_eq!(safe_component("aux.txt"), "_aux.txt");
        assert_eq!(safe_component("  "), "_");
        assert_eq!(
            safe_component(&"é".repeat(300)).chars().count(),
            MAX_COMPONENT
        );
        assert_eq!(safe_file_name("a:b.mp3"), "a_b.mp3");
    }

    #[test]
    fn long_file_name_keeps_extension() {
        let name = format!("{}.flac", "x".repeat(300));
        let safe = safe_file_name(&name);
        assert_eq!(safe.rsplit('.').next(), Some("flac"));
        assert_eq!(safe.chars().count(), MAX_COMPONENT + 5);
    }

    #[test]
    fn composes_paths_analyses_and_databases() {
        let c = compose(&input_with(vec![
            track(1, "Artista A", "C:/musicas/um.mp3"),
            track(2, "", "C:/outra/dois.mp3"),
        ]))
        .unwrap();
        assert_eq!(
            c.audio_copies,
            [
                AudioCopy {
                    from: PathBuf::from("C:/musicas/um.mp3"),
                    to: "Contents/Artista A/um.mp3".into()
                },
                AudioCopy {
                    from: PathBuf::from("C:/outra/dois.mp3"),
                    to: "Contents/Unknown Artist/dois.mp3".into()
                },
            ]
        );
        let paths: Vec<&str> = c.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"PIONEER/rekordbox/export.pdb"));
        assert!(paths.contains(&"PIONEER/rekordbox/exportLibrary.db"));
        assert_eq!(
            paths
                .iter()
                .filter(|p| p.rsplit('.').next() == Some("DAT"))
                .count(),
            2
        );
        assert_eq!(
            paths
                .iter()
                .filter(|p| p.rsplit('.').next() == Some("EXT"))
                .count(),
            2
        );
        assert_eq!(
            paths
                .iter()
                .filter(|p| p.rsplit('.').next() == Some("2EX"))
                .count(),
            2
        );

        // O caminho da análise gravado no banco é o do arquivo gerado.
        for t in &c.library.tracks {
            let p = t.analyze_path.trim_start_matches('/');
            assert!(paths.contains(&p), "{p}");
            assert_eq!(
                t.analyze_path,
                format!("{}/ANLZ0000.DAT", analysis_dir("PIONEER", &t.file_path))
            );
        }
        // Os bancos gerados leem de volta com os mesmos caminhos.
        let pdb = files(&c, "PIONEER/rekordbox/export.pdb");
        let read_back = crate::pdb::library::read_export_pdb(pdb)
            .unwrap()
            .to_export_library();
        assert_eq!(read_back.tracks.len(), 2);
        assert_eq!(read_back.tracks[0].file_path, "/Contents/Artista A/um.mp3");
        let one = files(&c, "PIONEER/rekordbox/exportLibrary.db");
        let read_back = crate::onelibrary::db::read_export_library(one).unwrap();
        assert_eq!(
            read_back.tracks[1].file_path,
            "/Contents/Unknown Artist/dois.mp3"
        );
    }

    #[test]
    fn reader_gets_back_tracks_grid_cues_and_playlists_from_both_databases() {
        use crate::reader::{Source, read_library};
        let mut input = input_with(vec![track(1, "Artista A", "C:/musicas/um.mp3")]);
        input.tracks[0].meta.cues = vec![
            Cue {
                slot: 1,
                start_ms: 1500,
                ..Cue::default()
            },
            Cue {
                slot: 0,
                start_ms: 4000,
                ..Cue::default()
            },
        ];
        let c = compose(&input).unwrap();
        let by_path = |c: &Composed, drop: &str| {
            c.files
                .iter()
                .filter(|f| f.path != drop)
                .map(|f| (f.path.clone(), f.bytes.clone()))
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        for (drop, source) in [
            ("PIONEER/rekordbox/export.pdb", Source::OneLibrary),
            ("PIONEER/rekordbox/exportLibrary.db", Source::Pdb),
        ] {
            let files = by_path(&c, drop);
            let got = read_library(&mut |p| {
                files
                    .get(p)
                    .cloned()
                    .ok_or_else(|| std::io::ErrorKind::NotFound.into())
            })
            .unwrap();
            assert_eq!(got.source, source);
            assert_eq!(got.tracks.len(), 1);
            let t = &got.tracks[0];
            assert_eq!(t.meta.artist, "Artista A");
            assert_eq!(t.grid.as_ref().unwrap().beats.len(), 1);
            assert!(t.has_waveforms);
            assert!(t.warnings.is_empty(), "{:?}", t.warnings);
            let mut cues: Vec<(u8, u32)> =
                t.meta.cues.iter().map(|c| (c.slot, c.start_ms)).collect();
            cues.sort_unstable();
            assert_eq!(cues, [(0, 4000), (1, 1500)]);
            assert_eq!(got.library.playlists.len(), 1);
        }
    }

    #[test]
    fn reader_warns_but_keeps_the_track_when_analysis_is_missing() {
        use crate::reader::read_library;
        let c = compose(&input_with(vec![track(1, "A", "C:/x/um.mp3")])).unwrap();
        let files: std::collections::BTreeMap<_, _> = c
            .files
            .iter()
            .filter(|f| !f.path.contains("ANLZ"))
            .map(|f| (f.path.clone(), f.bytes.clone()))
            .collect();
        let got = read_library(&mut |p| {
            files
                .get(p)
                .cloned()
                .ok_or_else(|| std::io::ErrorKind::NotFound.into())
        })
        .unwrap();
        assert_eq!(got.tracks.len(), 1);
        assert!(got.tracks[0].grid.is_none());
        assert!(
            got.tracks[0]
                .warnings
                .iter()
                .any(|w| w.contains("ANLZ0000"))
        );
        let none = read_library(&mut |_| Err(std::io::ErrorKind::NotFound.into()));
        assert!(matches!(none, Err(crate::reader::ReadError::NoDatabase)));
    }

    #[test]
    fn folder_playlists_survive_both_databases() {
        let mut input = input_with(vec![
            track(1, "A", "C:/x/um.mp3"),
            track(2, "B", "C:/y/dois.mp3"),
        ]);
        input.playlists = crate::playlists::from_folders(
            "DJPro",
            &[
                crate::playlists::FolderTrack {
                    id: 1,
                    rel_path: "Sets/2026/um.mp3",
                },
                crate::playlists::FolderTrack {
                    id: 2,
                    rel_path: "Sets/dois.mp3",
                },
            ],
        );
        let c = compose(&input).unwrap();
        let pdb = crate::pdb::library::read_export_pdb(files(&c, "PIONEER/rekordbox/export.pdb"))
            .unwrap()
            .to_export_library();
        let one = crate::onelibrary::db::read_export_library(files(
            &c,
            "PIONEER/rekordbox/exportLibrary.db",
        ))
        .unwrap();
        for lib in [pdb, one] {
            assert_eq!(lib.playlists.len(), input.playlists.len());
            let sets = lib
                .playlists
                .iter()
                .find(|p| p.name == "Sets" && p.is_folder)
                .unwrap();
            let year = lib.playlists.iter().find(|p| p.name == "2026").unwrap();
            assert_eq!(year.parent_id, sets.id);
            assert_eq!(year.track_ids, vec![1]);
        }
    }

    #[test]
    fn manual_playlists_keep_order_and_survive_both_databases() {
        use crate::playlists::{FolderTrack, ManualItem};
        let mut input = input_with(vec![
            track(1, "A", "C:/x/um.mp3"),
            track(2, "B", "C:/y/dois.mp3"),
        ]);
        let item = |id, parent, name: &str, folder, tracks: &[u32]| ManualItem {
            id,
            parent_id: parent,
            name: name.into(),
            is_folder: folder,
            track_ids: tracks.to_vec(),
        };
        input.playlists = crate::playlists::with_manual(
            crate::playlists::from_folders(
                "DJPro",
                &[FolderTrack {
                    id: 1,
                    rel_path: "um.mp3",
                }],
            ),
            &[
                item(1, None, "Sets", true, &[]),
                item(2, Some(1), "Sexta à noite", false, &[2, 1]),
                item(3, None, "Vazia", false, &[]),
            ],
        );
        let c = compose(&input).unwrap();
        let pdb = crate::pdb::library::read_export_pdb(files(&c, "PIONEER/rekordbox/export.pdb"))
            .unwrap()
            .to_export_library();
        let one = crate::onelibrary::db::read_export_library(files(
            &c,
            "PIONEER/rekordbox/exportLibrary.db",
        ))
        .unwrap();
        for lib in [pdb, one] {
            assert_eq!(lib.playlists.len(), input.playlists.len());
            let sets = lib.playlists.iter().find(|p| p.name == "Sets").unwrap();
            let friday = lib
                .playlists
                .iter()
                .find(|p| p.name == "Sexta à noite")
                .unwrap();
            assert_eq!(friday.parent_id, sets.id);
            assert_eq!(friday.track_ids, vec![2, 1], "a ordem do DJ é mantida");
            assert!(lib.playlists.iter().any(|p| p.name == "Vazia"));
        }
    }

    fn files<'a>(c: &'a Composed, path: &str) -> &'a [u8] {
        &c.files.iter().find(|f| f.path == path).unwrap().bytes
    }

    #[test]
    fn same_name_same_artist_gets_number() {
        let c = compose(&input_with(vec![
            track(1, "A", "C:/x/faixa.mp3"),
            track(2, "A", "C:/y/FAIXA.mp3"),
            track(3, "A", "C:/z/faixa.mp3"),
        ]))
        .unwrap();
        let destinations: Vec<&str> = c.audio_copies.iter().map(|a| a.to.as_str()).collect();
        // A terceira colide com a segunda sem diferenciar maiúsculas (como no FAT).
        assert_eq!(
            destinations,
            [
                "Contents/A/faixa.mp3",
                "Contents/A/FAIXA (2).mp3",
                "Contents/A/faixa (3).mp3"
            ]
        );
    }

    #[test]
    fn reserved_path_makes_the_audio_take_a_suffix_and_is_reported() {
        let mut input = input_with(vec![
            track(1, "A", "C:/x/faixa.mp3"),
            track(2, "A", "C:/x/outra.mp3"),
        ]);
        // Diferença de maiúsculas e barra inicial não importam (FAT).
        input.reserved_paths = vec!["/Contents/A/FAIXA.mp3".into()];
        let c = compose(&input).unwrap();
        let destinations: Vec<&str> = c.audio_copies.iter().map(|a| a.to.as_str()).collect();
        assert_eq!(
            destinations,
            ["Contents/A/faixa (2).mp3", "Contents/A/outra.mp3"]
        );
        assert_eq!(
            c.renamed,
            [RenamedAudio {
                wanted: "Contents/A/faixa.mp3".into(),
                actual: "Contents/A/faixa (2).mp3".into()
            }]
        );
        // Os bancos e o ANLZ já usam o caminho final.
        assert_eq!(c.library.tracks[0].file_path, "/Contents/A/faixa (2).mp3");
    }

    #[test]
    fn track_without_file_name_is_rejected() {
        let r = compose(&input_with(vec![track(9, "A", "/")]));
        assert_eq!(r.unwrap_err(), ComposeError::NoFileName(9));
    }

    #[test]
    fn database_error_propagates() {
        let mut input = input_with(vec![track(1, "A", "C:/x/a.mp3")]);
        input.created_date = "ontem".into();
        assert!(matches!(
            compose(&input).unwrap_err(),
            ComposeError::Build(BuildError::BadDate)
        ));
    }

    #[test]
    fn audio_already_on_the_stick_is_pointed_not_copied() {
        let mut input = input_with(vec![
            track(1, "A", "/mnt/pen/Musicas/House/um.mp3"),
            track(2, "B", "/home/dj/fora/dois.mp3"),
        ]);
        input.volume_root = Some(PathBuf::from("/mnt/pen"));
        let c = compose(&input).unwrap();
        assert_eq!(c.in_place, ["Musicas/House/um.mp3"]);
        assert_eq!(c.audio_copies.len(), 1);
        assert_eq!(c.audio_copies[0].to, "Contents/B/dois.mp3");
        assert_eq!(c.library.tracks[0].file_path, "/Musicas/House/um.mp3");
        assert_eq!(c.library.tracks[1].file_path, "/Contents/B/dois.mp3");
        // O ANLZ fica na pasta derivada do caminho real.
        let anlz = crate::anlz::AnlzFile::parse(files(&c, &c.library.tracks[0].analyze_path[1..]))
            .unwrap();
        assert_eq!(
            anlz.audio_path().unwrap().as_deref(),
            Some("/Musicas/House/um.mp3")
        );
    }

    #[test]
    fn in_place_rejects_unsafe_or_managed_locations() {
        let root = std::path::Path::new("/mnt/pen");
        let p = |s: &str| in_place_path(root, std::path::Path::new(s));
        assert_eq!(
            p("/mnt/pen/Contents/A/a.mp3").as_deref(),
            Some("/Contents/A/a.mp3")
        );
        assert_eq!(
            p("/mnt/pen/Música/ã.flac").as_deref(),
            Some("/Música/ã.flac")
        );
        assert_eq!(p("/mnt/pen/PIONEER/x.mp3"), None);
        assert_eq!(p("/mnt/pen/pioneer/x.mp3"), None);
        assert_eq!(p("/mnt/pen/.djpro/trash/x.mp3"), None);
        assert_eq!(p("/mnt/pen/A/b:c.mp3"), None);
        assert_eq!(p("/mnt/pen/A./b.mp3"), None);
        assert_eq!(p("/mnt/pen/CON/b.mp3"), None);
        assert_eq!(p("/mnt/pen"), None);
        assert_eq!(p("/mnt/outro/a.mp3"), None);
        assert_eq!(
            p(&format!(
                "/mnt/pen/{}/{}.mp3",
                "p".repeat(120),
                "n".repeat(130)
            )),
            None
        );
    }

    #[test]
    fn two_tracks_on_the_same_stick_file_do_not_share_a_path() {
        let mut input = input_with(vec![
            track(1, "A", "/mnt/pen/M/um.mp3"),
            track(2, "A", "/mnt/pen/M/um.mp3"),
        ]);
        input.volume_root = Some(PathBuf::from("/mnt/pen"));
        let c = compose(&input).unwrap();
        assert_eq!(c.in_place.len(), 1);
        assert_eq!(c.audio_copies.len(), 1);
    }
}
