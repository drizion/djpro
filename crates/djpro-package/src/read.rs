//! Ler o pacote, extrair as músicas e aplicar as análises.

use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
};

use djpro_core::{
    ids::TrackId,
    jobs::{CancelToken, JobProgress, ProgressSink},
    workspace::WorkspaceConfig,
};
use djpro_db::{
    manifest::{self, Manifest, Match, Options, Preview},
    portable_playlists::{self, ImportReport, Item},
};
use rusqlite::Connection;
use serde::Serialize;
use zip::ZipArchive;

use crate::{Error, FORMAT, HEADER, Header, MANIFEST, PLAYLISTS, Result, VERSION, WORKSPACE};

const COPY_BUF: usize = 4 * 1024 * 1024;
/// Documentos pequenos (cabeçalho, manifesto, playlists): limite para não ler lixo gigante.
const MAX_DOC: u64 = 512 * 1024 * 1024;

/// Nome da música dentro do ZIP: o índice da entrada garante unicidade e o nome do arquivo ajuda
/// quem abre o pacote com outro programa.
pub(crate) fn zip_name(entry: usize, rel_path: &str) -> String {
    let file = rel_path.rsplit('/').next().unwrap_or(rel_path);
    format!("audio/{entry:06}-{}", clean_component(file))
}

/// Deixa um nome seguro para qualquer sistema de arquivos: sem separadores, sem caracteres
/// reservados do Windows, sem `.`/`..` e sem ponto ou espaço no fim.
pub(crate) fn clean_component(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    s = s.trim_end_matches(['.', ' ']).to_owned();
    if s.is_empty() || s.chars().all(|c| c == '.') {
        s = "_".into();
    }
    s
}

/// Um pacote aberto: cabeçalho, manifesto e playlists já lidos; o áudio é lido sob demanda.
#[derive(Debug)]
pub struct Package {
    path: PathBuf,
    pub header: Header,
    pub manifest: Manifest,
    pub playlists: Vec<Item>,
    config_toml: String,
}

fn read_doc(zip: &mut ZipArchive<BufReader<File>>, name: &str) -> Result<Vec<u8>> {
    let f = zip.by_name(name).map_err(|_| Error::NotAPackage)?;
    if f.size() > MAX_DOC {
        return Err(Error::Corrupt(format!("{name} grande demais")));
    }
    let mut buf = Vec::new();
    f.take(MAX_DOC)
        .read_to_end(&mut buf)
        .map_err(|e| Error::Corrupt(e.to_string()))?;
    Ok(buf)
}

impl Package {
    /// Abre e valida o pacote (lê só os documentos pequenos, não as músicas).
    ///
    /// # Errors
    /// [`Error::NotAPackage`] se não for um pacote do DJPro ou for de versão futura.
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        let mut zip = ZipArchive::new(BufReader::new(file)).map_err(|_| Error::NotAPackage)?;
        let header: Header =
            serde_json::from_slice(&read_doc(&mut zip, HEADER)?).map_err(|_| Error::NotAPackage)?;
        if header.format != FORMAT || header.version > VERSION {
            return Err(Error::NotAPackage);
        }
        let manifest = manifest::parse(
            &String::from_utf8(read_doc(&mut zip, MANIFEST)?)
                .map_err(|_| Error::Corrupt("manifesto".into()))?,
        )?;
        let playlists: Vec<Item> = serde_json::from_slice(&read_doc(&mut zip, PLAYLISTS)?)
            .map_err(|e| Error::Corrupt(e.to_string()))?;
        let config_toml = String::from_utf8(read_doc(&mut zip, WORKSPACE)?)
            .map_err(|_| Error::Corrupt("workspace".into()))?;
        // Índices fora do manifesto: pacote adulterado ou truncado.
        let n = manifest.tracks.len();
        if header.audio.iter().any(|a| a.entry >= n)
            || playlists.iter().flat_map(|p| &p.tracks).any(|t| *t >= n)
        {
            return Err(Error::Corrupt("índice fora do manifesto".into()));
        }
        Ok(Self {
            path: path.to_path_buf(),
            header,
            manifest,
            playlists,
            config_toml,
        })
    }

    /// Configuração da área de trabalho de origem (sem pastas), para criar a nova.
    ///
    /// # Errors
    /// Pacote corrompido.
    pub fn config(&self) -> Result<WorkspaceConfig> {
        toml::from_str(&self.config_toml).map_err(|e| Error::Corrupt(e.to_string()))
    }
}

/// Uma música colocada no computador: a entrada do manifesto e onde ficou o arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub entry: usize,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ExtractReport {
    pub written: usize,
    /// Já havia um arquivo igual (mesmo tamanho) no destino: reaproveitado, não copiado de novo.
    pub reused: usize,
    /// Nome ocupado por outro arquivo: a música ganhou ` (2)` e o outro ficou intacto.
    pub renamed: usize,
    pub bytes: u64,
    #[serde(skip)]
    pub placed: Vec<Placed>,
}

fn safe_target(dest: &Path, source: &str, rel: &str) -> PathBuf {
    let mut p = dest.join(clean_component(source));
    for part in rel
        .split('/')
        .filter(|c| !c.is_empty() && *c != "." && *c != "..")
    {
        p.push(clean_component(part));
    }
    p
}

fn with_suffix(path: &Path, n: u32) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = match path.extension() {
        Some(e) => format!("{stem} ({n}).{}", e.to_string_lossy()),
        None => format!("{stem} ({n})"),
    };
    path.with_file_name(name)
}

/// Copia as músicas do pacote para `dest/<pasta de origem>/<caminho>`, uma por vez e em ordem.
/// Nunca sobrescreve: veja [`ExtractReport`].
///
/// # Errors
/// E/S, pacote corrompido (soma de verificação do ZIP), [`Error::Canceled`]. O que já foi
/// copiado fica (a importação pode ser refeita: o que está pronto é reaproveitado).
pub fn extract_audio(
    pkg: &Package,
    dest: &Path,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
) -> Result<ExtractReport> {
    let file = File::open(&pkg.path).map_err(|e| Error::io(&pkg.path, e))?;
    let mut zip = ZipArchive::new(BufReader::new(file)).map_err(|_| Error::NotAPackage)?;
    let mut order: Vec<&crate::AudioFile> = pkg.header.audio.iter().collect();
    order.sort_by(|a, b| (&a.source, &a.rel_path).cmp(&(&b.source, &b.rel_path)));
    let total = order.len() as u64;
    let mut report = ExtractReport::default();
    for (n, a) in order.into_iter().enumerate() {
        if cancel.is_canceled() {
            return Err(Error::Canceled);
        }
        progress.report(JobProgress {
            done: n as u64,
            total: Some(total),
            stage_key: "package-stage-extract".into(),
        });
        let base = safe_target(dest, &a.source, &a.rel_path);
        let (target, renamed) = free_target(&base, a.size);
        if let Some(existing) = target.metadata().ok().filter(|m| m.len() == a.size) {
            let _ = existing;
            report.reused += 1;
            report.placed.push(Placed {
                entry: a.entry,
                path: target,
            });
            continue;
        }
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let mut src = zip
            .by_name(&zip_name(a.entry, &a.rel_path))
            .map_err(|_| Error::Corrupt(format!("música ausente: {}", a.rel_path)))?;
        let mut tmp = target.as_os_str().to_owned();
        tmp.push(".part");
        let tmp = PathBuf::from(tmp);
        let copied = (|| -> std::io::Result<u64> {
            let mut out = BufWriter::with_capacity(COPY_BUF, File::create(&tmp)?);
            let n = std::io::copy(&mut BufReader::with_capacity(COPY_BUF, &mut src), &mut out)?;
            out.flush()?;
            out.into_inner()
                .map_err(std::io::IntoInnerError::into_error)?
                .sync_all()?;
            Ok(n)
        })();
        match copied {
            Ok(n) if n == a.size => {}
            Ok(_) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(Error::Corrupt(format!("tamanho diferente: {}", a.rel_path)));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(Error::io(&target, e));
            }
        }
        std::fs::rename(&tmp, &target).map_err(|e| Error::io(&target, e))?;
        report.written += 1;
        report.renamed += usize::from(renamed);
        report.bytes += a.size;
        report.placed.push(Placed {
            entry: a.entry,
            path: target,
        });
    }
    Ok(report)
}

/// Onde as músicas do pacote estão em `dest` **sem copiar nada**: o que a extração já colocou
/// (mesmo caminho e tamanho). Serve para aplicar as análises depois de escanear.
#[must_use]
pub fn locate_placed(pkg: &Package, dest: &Path) -> Vec<Placed> {
    pkg.header
        .audio
        .iter()
        .filter_map(|a| {
            let (path, _) = free_target(&safe_target(dest, &a.source, &a.rel_path), a.size);
            path.metadata()
                .ok()
                .filter(|m| m.len() == a.size)
                .map(|_| Placed {
                    entry: a.entry,
                    path,
                })
        })
        .collect()
}

/// O primeiro nome livre (`x.mp3`, `x (2).mp3`...) ou um já ocupado por arquivo de mesmo tamanho.
fn free_target(base: &Path, size: u64) -> (PathBuf, bool) {
    let mut cand = base.to_path_buf();
    let mut n = 1;
    loop {
        match cand.metadata() {
            Err(_) => return (cand, n > 1),
            Ok(m) if m.len() == size => return (cand, n > 1),
            Ok(_) => {
                n += 1;
                cand = with_suffix(base, n);
            }
        }
    }
}

/// O que a aplicação das análises fez.
#[derive(Debug, Clone, Serialize)]
pub struct Applied {
    pub changes: Preview,
    pub playlists: ImportReport,
    /// Entradas do pacote sem faixa correspondente nesta biblioteca (faltam músicas): o projeto
    /// abre assim mesmo; religar pelo hash (§7.8) as encontra depois.
    pub unmatched: usize,
}

/// Aplica manifesto e playlists na biblioteca. Primeiro pelos arquivos que a extração colocou
/// (`placed`, exatos); o resto pela assinatura (hash do áudio, do arquivo, fingerprint).
///
/// # Errors
/// Falha de banco.
pub fn apply(
    conn: &mut Connection,
    pkg: &Package,
    placed: &[Placed],
    similar: &dyn Fn(&[u32], &[u32]) -> f32,
    overwrite: bool,
    now: i64,
) -> Result<Applied> {
    let by_path = manifest::match_by_paths(
        conn,
        &placed
            .iter()
            .map(|p| (p.entry, p.path.clone()))
            .collect::<Vec<_>>(),
    )?;
    let mut matches: Vec<Match> = by_path;
    let entries_done: std::collections::HashSet<usize> = matches.iter().map(|m| m.entry).collect();
    let tracks_done: std::collections::HashSet<TrackId> = matches.iter().map(|m| m.track).collect();
    matches.extend(
        manifest::match_entries(conn, &pkg.manifest, similar)?
            .into_iter()
            .filter(|m| !entries_done.contains(&m.entry) && !tracks_done.contains(&m.track)),
    );
    let work = manifest::collect(conn, &pkg.manifest, &matches, Options { overwrite })?;
    let applied = manifest::apply(conn, &work, now)?;
    let track_of: std::collections::HashMap<usize, TrackId> =
        matches.iter().map(|m| (m.entry, m.track)).collect();
    let playlists = portable_playlists::import(conn, &pkg.playlists, &track_of, now)?;
    let mut paired: Vec<usize> = matches.iter().map(|m| m.entry).collect();
    paired.sort_unstable();
    paired.dedup();
    Ok(Applied {
        changes: applied.preview,
        playlists,
        unmatched: pkg.manifest.tracks.len() - paired.len(),
    })
}
