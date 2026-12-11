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

use std::collections::BTreeSet;
use std::path::PathBuf;

use unicode_normalization::{UnicodeNormalization, is_nfc};

use crate::analysis::{AnalysisFiles, TrackAnalysis};
use crate::analysis_path::analysis_dir;
use crate::anlz::BeatGrid;
use crate::model::{BuildError, ExportLibrary, ExportPlaylist, ExportTrack};
use crate::onelibrary::db::build_export_library;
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
    /// Quantos itens (arquivos e pastas) cada pasta do pendrive já tem, com a chave no formato
    /// `/Pasta/Sub` (relativa à raiz, em minúsculas). Pasta que não está aqui conta como pequena.
    /// Serve para o limite [`MAX_FOLDER_ITEMS`].
    pub folder_items: std::collections::BTreeMap<String, usize>,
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
    /// Áudios que já estavam no pendrive mas estouram um limite dos aparelhos e por isso foram
    /// copiados para `Contents/` (spec §14.2).
    pub limit_copies: Vec<LimitCopy>,
}

/// Qual limite do aparelho um áudio no pendrive passou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKind {
    /// Mais de [`MAX_FOLDER_DEPTH`] níveis de pasta.
    Depth,
    /// A pasta tem mais de [`MAX_FOLDER_ITEMS`] itens.
    Items,
}

/// Um áudio que seria apontado no lugar, mas foi copiado para `Contents/` por causa de um limite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitCopy {
    /// Onde o áudio está (relativo à raiz, com `/`, sem barra inicial).
    pub path: String,
    pub kind: LimitKind,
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
    #[error(transparent)]
    TooManyTracks(#[from] crate::track_limit::TooManyTracks),
}

/// Compõe a pasta do pendrive.
///
/// # Errors
///
/// Se há mais faixas que o `export.pdb` aguenta ([`crate::track_limit`]), se uma faixa não tem nome de arquivo ou se os bancos não puderem ser montados (ids repetidos,
/// playlist citando faixa inexistente, data mal formada, tom desconhecido…).
pub fn compose(input: &ComposeInput) -> Result<Composed, ComposeError> {
    crate::track_limit::check(input.tracks.len())?;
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
    let mut limit_copies = Vec::new();

    // Faixas que já estão no pendrive: o caminho é o de onde estão e vale para todas, então
    // entram primeiro e nenhuma cópia cai em cima delas.
    let placed = place_in_audio(input, &mut taken_audio, &mut limit_copies);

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
        let mut meta = nfc_track(&t.meta);
        meta.file_path = audio_path;
        meta.analyze_path = analyze_path;
        tracks.push(meta);
    }

    let library = ExportLibrary {
        device_name: nfc(&input.device_name),
        created_date: input.created_date.clone(),
        master_db_id: input.master_db_id,
        tracks,
        playlists: input
            .playlists
            .iter()
            .map(|p| ExportPlaylist {
                name: nfc(&p.name),
                ..p.clone()
            })
            .collect(),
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
        limit_copies,
    })
}

/// Maior caminho (em unidades UTF-16) que o DJPro aponta no lugar. O Rekordbox não documenta o
/// limite dos aparelhos; acima disso o áudio é copiado para `Contents/`, que usa nomes curtos.
const MAX_IN_PLACE_PATH: usize = 240;

/// Para cada faixa, o caminho onde ela já está no pendrive (ou `None` se deve ser copiada).
/// Anota em `limit_copies` as que estouram um limite dos aparelhos.
fn place_in_audio(
    input: &ComposeInput,
    taken_audio: &mut BTreeSet<String>,
    limit_copies: &mut Vec<LimitCopy>,
) -> Vec<Option<String>> {
    input
        .tracks
        .iter()
        .map(|t| {
            let root = input.volume_root.as_deref()?;
            let path = in_place_path(root, &t.source)?;
            if let Some(kind) = limit_exceeded(&path, &input.folder_items) {
                limit_copies.push(LimitCopy {
                    path: path.trim_start_matches('/').to_owned(),
                    kind,
                });
                return None;
            }
            // Duas faixas no mesmo arquivo (ou em nomes que só diferem em caixa) cairiam no mesmo
            // caminho: a primeira fica no lugar e as outras seguem o caminho normal.
            taken_audio.insert(path.to_lowercase()).then_some(path)
        })
        .collect()
}

/// Níveis de pasta que os aparelhos navegam (sem contar o arquivo). Fonte de terceiros; vale como
/// pista até o teste em hardware.
pub const MAX_FOLDER_DEPTH: usize = 8;
/// Itens por pasta que os aparelhos listam. Fonte de terceiros; vale como pista até o teste.
pub const MAX_FOLDER_ITEMS: usize = 10_000;

/// Qual limite o áudio em `path` (`/Pasta/arquivo.mp3`) passa, se algum.
fn limit_exceeded(
    path: &str,
    folder_items: &std::collections::BTreeMap<String, usize>,
) -> Option<LimitKind> {
    let (dir, _) = path.rsplit_once('/')?;
    if dir.split('/').filter(|p| !p.is_empty()).count() > MAX_FOLDER_DEPTH {
        return Some(LimitKind::Depth);
    }
    if folder_items.get(&dir.to_lowercase()).copied().unwrap_or(0) > MAX_FOLDER_ITEMS {
        return Some(LimitKind::Items);
    }
    None
}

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

/// O texto em Unicode NFC (forma composta): `a` + `◌̃` vira `ã`. Os bancos, o ANLZ e o nome no
/// disco usam sempre esta forma, para o aparelho encontrar o arquivo qualquer que seja a origem.
fn nfc(text: &str) -> String {
    text.nfc().collect()
}

/// A faixa com todo texto em NFC (o caminho do áudio e do ANLZ são preenchidos depois).
fn nfc_track(t: &ExportTrack) -> ExportTrack {
    ExportTrack {
        title: nfc(&t.title),
        artist: nfc(&t.artist),
        album: nfc(&t.album),
        genre: nfc(&t.genre),
        label: nfc(&t.label),
        key: t.key.clone(),
        comment: nfc(&t.comment),
        mix_name: nfc(&t.mix_name),
        isrc: nfc(&t.isrc),
        ..t.clone()
    }
}

/// `true` se o componente já é um nome que o FAT/exFAT guarda sem mudar (o contrário de
/// [`safe_component`] ter de alterá-lo).
fn component_is_safe(part: &str) -> bool {
    // Um nome em NFD (comum vindo do macOS) não fica onde está: o áudio é copiado com o nome em
    // NFC, o mesmo que vai para os bancos e para o caminho do ANLZ.
    is_nfc(part) && !part.is_empty() && part.chars().count() <= 255 && safe_component_exact(part)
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
        .nfc()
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
            folder_items: std::collections::BTreeMap::default(),
        }
    }

    fn big_library(n: u32) -> ComposeInput {
        let base = track(1, "Artista", "/musicas/f1.mp3");
        let tracks = (1..=n)
            .map(|i| {
                let mut t = base.clone();
                t.meta.id = i;
                t.meta.title = format!("Faixa {i}");
                t.source = PathBuf::from(format!("/musicas/f{i}.mp3"));
                t
            })
            .collect();
        input_with(tracks)
    }

    #[test]
    fn biblioteca_no_limite_de_faixas_compoe() {
        assert_eq!(crate::track_limit::MAX_TRACKS, 10_000);
        let c = compose(&big_library(10_000)).unwrap();
        assert!(c.files.iter().any(|f| f.path.ends_with("export.pdb")));
    }

    #[test]
    fn biblioteca_acima_do_limite_e_recusada() {
        let err = compose(&big_library(10_001)).unwrap_err();
        assert!(matches!(err, ComposeError::TooManyTracks(e) if e.count == 10_001));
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

    // "João Gonçalves - Café.mp3" com acentos decompostos (NFD), como o macOS entrega.
    const NFD_ARTIST: &str = "Joa\u{303}o Gon\u{e7}alves";
    const NFD_FILE: &str = "Cafe\u{301} Ta\u{303}.mp3";

    #[test]
    fn nfd_names_end_identical_on_disk_and_in_databases() {
        let artist_decomposed = "Joa\u{303}o Gonc\u{327}alves";
        let mut t = track(1, artist_decomposed, &format!("/musicas/{NFD_FILE}"));
        t.meta.title = "Cafe\u{301}".into();
        t.meta.album = "A\u{303}lbum".into();
        let mut input = input_with(vec![t]);
        input.device_name = "Pe\u{301}".into();
        input.playlists[0].name = "Sele\u{301}c\u{327}a\u{303}o".into();
        let c = compose(&input).unwrap();

        let artist_composed = "Jo\u{e3}o Gon\u{e7}alves";
        let file_composed = "Caf\u{e9} T\u{e3}.mp3";
        let expected = format!("Contents/{artist_composed}/{file_composed}");
        assert_eq!(c.audio_copies[0].to, expected);
        let track = &c.library.tracks[0];
        assert_eq!(track.file_path, format!("/{expected}"));
        assert_eq!(track.title, "Caf\u{e9}");
        assert_eq!(track.album, "\u{c3}lbum");
        assert_eq!(c.library.device_name, "P\u{e9}");
        assert_eq!(c.library.playlists[0].name, "Sel\u{e9}\u{e7}\u{e3}o");
        // Nenhum texto dos bancos ficou decomposto.
        for s in [
            &track.file_path,
            &track.title,
            &track.album,
            &c.library.device_name,
        ] {
            assert!(is_nfc(s), "{s:?}");
        }
        // Os dois bancos e o ANLZ citam o caminho em NFC e nunca em NFD.
        let old_path = format!("{artist_decomposed}/");
        let old_bytes: Vec<u8> = old_path.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let new_bytes: Vec<u8> = format!("{artist_composed}/")
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        let has = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|w| w == needle);
        for f in c.files.iter().filter(|f| {
            std::path::Path::new(&f.path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("DAT"))
        }) {
            assert!(has(&f.bytes, &new_bytes), "{}", f.path);
            assert!(!has(&f.bytes, &old_bytes), "{}", f.path);
        }
    }

    #[test]
    fn in_place_nfd_audio_is_copied_with_nfc_name() {
        let src = format!("/mnt/pen/{NFD_ARTIST}/{NFD_FILE}");
        let mut input = input_with(vec![track(1, "X", &src)]);
        input.volume_root = Some(PathBuf::from("/mnt/pen"));
        let c = compose(&input).unwrap();
        assert_eq!(c.in_place, Vec::<String>::new());
        assert_eq!(c.audio_copies.len(), 1);
        assert!(is_nfc(&c.audio_copies[0].to));
        // Em NFC, o mesmo arquivo continua onde está.
        let src = "/mnt/pen/Jo\u{e3}o/Caf\u{e9}.mp3";
        let mut input = input_with(vec![track(1, "X", src)]);
        input.volume_root = Some(PathBuf::from("/mnt/pen"));
        assert_eq!(
            compose(&input).unwrap().in_place,
            ["Jo\u{e3}o/Caf\u{e9}.mp3"]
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

    #[test]
    fn too_deep_or_too_full_folders_become_copies() {
        let deep = "/mnt/pen/a/b/c/d/e/f/g/h/i/fundo.mp3";
        let ok8 = "/mnt/pen/a/b/c/d/e/f/g/h/oito.mp3";
        let mut input = input_with(vec![
            track(1, "A", deep),
            track(2, "A", ok8),
            track(3, "A", "/mnt/pen/Cheia/x.mp3"),
            track(4, "A", "/mnt/pen/Folga/y.mp3"),
        ]);
        input.volume_root = Some(PathBuf::from("/mnt/pen"));
        input.folder_items = [
            ("/cheia".to_owned(), MAX_FOLDER_ITEMS + 1),
            ("/folga".to_owned(), MAX_FOLDER_ITEMS),
        ]
        .into();
        let c = compose(&input).unwrap();
        assert_eq!(c.in_place.len(), 2);
        assert_eq!(c.in_place[0], "a/b/c/d/e/f/g/h/oito.mp3");
        assert_eq!(c.audio_copies.len(), 2);
        assert!(c.audio_copies.iter().all(|a| a.to.starts_with("Contents/")));
        assert_eq!(
            c.limit_copies,
            [
                LimitCopy {
                    path: "a/b/c/d/e/f/g/h/i/fundo.mp3".into(),
                    kind: LimitKind::Depth
                },
                LimitCopy {
                    path: "Cheia/x.mp3".into(),
                    kind: LimitKind::Items
                },
            ]
        );
        assert!(c.library.tracks[0].file_path.starts_with("/Contents/"));
    }
}
