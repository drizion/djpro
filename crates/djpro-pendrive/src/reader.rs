//! Leitura de uma Device Library já pronta (pendrive do Rekordbox ou Pendrive DJPro): junta o
//! banco (`exportLibrary.db` ou `export.pdb`) com os arquivos de análise de cada faixa.
//!
//! Só entende **bytes**: quem chama entrega uma função `read` que devolve o conteúdo de um
//! arquivo a partir do caminho relativo à raiz (`PIONEER/rekordbox/export.pdb`). Assim este
//! crate nunca abre pendrive nenhum; a regra de *qual* pendrive pode ser lido é da guarda
//! (`djpro-pendrive-guard::readonly`, spec §14.2.9).
//!
//! O que a leitura traz: metadados, tom, nota, cor, playlists, grade de batidas e cues (hot
//! cues, memória e loops). As ondas **não** são decodificadas: o leitor só diz se a faixa as
//! tem ([`ReadTrack::has_waveforms`]) para o DJPro poder reaproveitar os arquivos de análise.

use std::io;

use crate::anlz::{AnlzError, AnlzFile, BeatGrid};
use crate::cues::{Cue, ExtendedCueList, LegacyCueList};
use crate::model::{ExportLibrary, ExportTrack};
use crate::onelibrary::db::read_export_library;
use crate::pdb::library::read_export_pdb;

/// De qual banco a biblioteca foi lida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `exportLibrary.db` (`OneLibrary`; tem os cues no próprio banco).
    OneLibrary,
    /// `export.pdb` (os cues só existem nos arquivos de análise).
    Pdb,
}

/// Uma faixa lida, com o que veio da análise.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadTrack {
    /// Metadados e cues (`slot` 0 = memória, 1 a 16 = hot cue A a P).
    pub meta: ExportTrack,
    pub grid: Option<BeatGrid>,
    /// Há ondas coloridas (`PWV5` no `.EXT`) para reaproveitar.
    pub has_waveforms: bool,
    /// Avisos desta faixa (análise ausente, ilegível…). A faixa entra mesmo assim.
    pub warnings: Vec<String>,
}

/// A biblioteca lida.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadLibrary {
    pub source: Source,
    /// Nome do aparelho, data e playlists, como gravados.
    pub library: ExportLibrary,
    pub tracks: Vec<ReadTrack>,
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("o pendrive não tem export.pdb nem exportLibrary.db")]
    NoDatabase,
    #[error("não consegui ler {file}: {motivo}")]
    Database { file: &'static str, motivo: String },
}

const ONE_LIBRARY: &str = "PIONEER/rekordbox/exportLibrary.db";
const PDB: &str = "PIONEER/rekordbox/export.pdb";

/// Lê a biblioteca. Prefere o `exportLibrary.db` (tem os cues no banco) e cai para o
/// `export.pdb`; se o preferido estiver ilegível mas o outro existir, usa o outro.
///
/// `read` devolve o arquivo ou um erro com `io::ErrorKind::NotFound` se ele não existir.
///
/// # Errors
///
/// Se não houver banco legível. Falha de análise de uma faixa **não** é erro: vira aviso.
pub fn read_library(
    read: &mut dyn FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<ReadLibrary, ReadError> {
    let mut first_error = None;
    let mut found = None;

    match read(ONE_LIBRARY) {
        Ok(bytes) => match read_export_library(&bytes) {
            Ok(lib) => found = Some((Source::OneLibrary, lib)),
            Err(e) => {
                first_error = Some(ReadError::Database {
                    file: "exportLibrary.db",
                    motivo: e.to_string(),
                });
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => {
            first_error = Some(ReadError::Database {
                file: "exportLibrary.db",
                motivo: e.to_string(),
            });
        }
    }
    if found.is_none() {
        match read(PDB) {
            Ok(bytes) => match read_export_pdb(&bytes) {
                Ok(lib) => found = Some((Source::Pdb, lib.to_export_library())),
                Err(e) => {
                    first_error.get_or_insert(ReadError::Database {
                        file: "export.pdb",
                        motivo: e.to_string(),
                    });
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                first_error.get_or_insert(ReadError::Database {
                    file: "export.pdb",
                    motivo: e.to_string(),
                });
            }
        }
    }
    let (source, library) = found.ok_or_else(|| first_error.unwrap_or(ReadError::NoDatabase))?;

    let tracks = library
        .tracks
        .iter()
        .map(|t| read_track(t, source, read))
        .collect();
    Ok(ReadLibrary {
        source,
        library,
        tracks,
    })
}

fn read_track(
    meta: &ExportTrack,
    source: Source,
    read: &mut dyn FnMut(&str) -> io::Result<Vec<u8>>,
) -> ReadTrack {
    let mut meta = meta.clone();
    let mut warnings = Vec::new();
    let mut grid = None;
    let mut has_waveforms = false;
    let dat_path = meta.analyze_path.trim_start_matches('/').to_owned();

    if dat_path.is_empty() {
        warnings.push("faixa sem arquivo de análise".to_owned());
    } else {
        let dat = load(read, &dat_path, &mut warnings);
        let ext_path = swap_extension(&dat_path, "EXT");
        let ext = load(read, &ext_path, &mut warnings);

        if let Some(dat) = &dat {
            match dat.beat_grid() {
                Ok(g) => grid = g,
                Err(e) => warnings.push(format!("grade ilegível: {e}")),
            }
        }
        if let Some(ext) = &ext {
            has_waveforms = ext.section(b"PWV5").is_some();
        }
        // No OneLibrary os cues já vieram do banco; no `export.pdb`, só da análise.
        if source == Source::Pdb || meta.cues.is_empty() {
            match cues_from_analysis(dat.as_ref(), ext.as_ref()) {
                Ok(cues) => meta.cues = cues,
                Err(e) => warnings.push(format!("cues ilegíveis: {e}")),
            }
        }
    }
    ReadTrack {
        meta,
        grid,
        has_waveforms,
        warnings,
    }
}

fn load(
    read: &mut dyn FnMut(&str) -> io::Result<Vec<u8>>,
    path: &str,
    warnings: &mut Vec<String>,
) -> Option<AnlzFile> {
    match read(path) {
        Ok(bytes) => match AnlzFile::parse(&bytes) {
            Ok(f) => Some(f),
            Err(e) => {
                warnings.push(format!("{path}: {e}"));
                None
            }
        },
        Err(e) => {
            warnings.push(format!("{path}: {e}"));
            None
        }
    }
}

fn swap_extension(path: &str, ext: &str) -> String {
    path.rsplit_once('.')
        .map_or_else(|| path.to_owned(), |(base, _)| format!("{base}.{ext}"))
}

/// Cues da análise: prefere o formato estendido (`PCO2`, com cor e nome) do `.EXT`; sem ele,
/// junta os `PCOB` do `.DAT` (hot cues A a C e memória) e do `.EXT` (hot cues D a P).
fn cues_from_analysis(
    dat: Option<&AnlzFile>,
    ext: Option<&AnlzFile>,
) -> Result<Vec<Cue>, AnlzError> {
    if let Some(ext) = ext {
        let extended: Vec<_> = ext
            .sections
            .iter()
            .filter(|s| &s.fourcc == b"PCO2")
            .map(ExtendedCueList::from_section)
            .collect::<Result<_, _>>()?;
        if !extended.is_empty() {
            return Ok(extended.into_iter().flat_map(|l| l.cues).collect());
        }
    }
    let mut cues = Vec::new();
    for file in [dat, ext].into_iter().flatten() {
        for s in file.sections.iter().filter(|s| &s.fourcc == b"PCOB") {
            cues.extend(LegacyCueList::from_section(s)?.cues);
        }
    }
    Ok(cues)
}
