//! Validador estrito de pendrive (spec §14.2.8, issue #105).
//!
//! Lê a Device Library de um pendrive **como um aparelho leria**: sem perdoar nada. O leitor
//! comum do crate ([`crate::reader`]) é tolerante de propósito (um nome estranho não pode impedir
//! a importação); este aqui faz o contrário e aponta tudo que um player poderia ler errado.
//!
//! Três camadas:
//!
//! 1. **Estrutura** (`pdb`, `anlz`): ponteiros, tamanhos, ordem das seções, cadeias de páginas,
//!    máscaras de presença, textos e limites de campo, lidos direto dos bytes por um leitor
//!    próprio, independente do `PdbFile::parse` e do `AnlzFile::parse`.
//! 2. **Ids cruzados**: faixa → artista/álbum/gênero/tom/capa, playlist → faixa, faixa → áudio e
//!    análise (`PPTH` igual ao caminho do banco), `export.pdb` × `exportLibrary.db`.
//! 3. **Pendrive de controle** (`control`): se houver um pendrive exportado pelo Rekordbox,
//!    compara a forma (tabelas, seções, tamanhos fixos, campos constantes). Sem ele, valem as
//!    regras do próprio formato (`docs/FORMATO_PENDRIVE.md`).
//!
//! Só lê. Nenhuma função aqui grava ou abre arquivo: quem chama entrega um [`Volume`].
//!
//! # Gravidade
//!
//! - [`Severity::Error`]: um leitor leria lixo ou fora dos limites, ou duas partes do pendrive se
//!   contradizem. Pendrive com erro **não deve ser levado ao aparelho**.
//! - [`Severity::Warning`]: foge do que o Rekordbox escreve, mas não há prova de que o aparelho
//!   rejeite. É o que mais interessa conferir no teste com hardware.
//!
//! # Segundo leitor independente
//!
//! As especificações Kaitai da Deep Symmetry (`rekordbox_pdb.ksy`, `rekordbox_anlz.ksy`, no
//! `crate-digger`, licença EPL-2.0 com opção MPL-2.0/LGPL-3) **não foram copiadas nem
//! embutidas**. O leitor estrito é escrito aqui a partir do que o formato diz (e do
//! `FORMATO_PENDRIVE.md`); as especificações servem como segundo leitor *externo*, rodado à mão
//! (veja `docs/FORMATO_PENDRIVE.md`, seção "Validador estrito").

#![allow(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    clippy::trivially_copy_pass_by_ref,
    clippy::similar_names,
    clippy::case_sensitive_file_extension_comparisons
)]

mod anlz;
mod control;
mod pdb;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::io;

use crate::analysis_path::analysis_dir;
use crate::model::ExportLibrary;
use crate::onelibrary::db::read_export_library;
use crate::pdb::rows::Track;

const PDB_PATH: &str = "PIONEER/rekordbox/export.pdb";
const ONE_LIBRARY_PATH: &str = "PIONEER/rekordbox/exportLibrary.db";

/// O pendrive visto como um conjunto de arquivos, só para leitura.
pub trait Volume {
    /// Conteúdo do arquivo (caminho relativo à raiz, com `/`, sem barra inicial). Erro com
    /// [`io::ErrorKind::NotFound`] se não existir.
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>>;
    /// Tamanho do arquivo, ou `None` se não existir. Não precisa ler o conteúdo.
    fn size(&mut self, path: &str) -> Option<u64>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Foge do que o Rekordbox escreve; sem prova de que o aparelho rejeite.
    Warning,
    /// Um leitor leria lixo ou as partes se contradizem.
    Error,
}

/// Uma divergência: onde, o quê, o que se esperava e o que foi encontrado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    /// Arquivo (relativo à raiz) ou `controle:<arquivo>`.
    pub file: String,
    /// Campo, seção, tabela ou linha (`tabela 0 linha 3 · tempo`).
    pub field: String,
    pub expected: String,
    pub found: String,
}

/// O que foi conferido, para o relatório não parecer "tudo certo" quando não leu nada.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub pdb_pages: usize,
    pub tracks: usize,
    pub anlz_files: usize,
    /// Faixas casadas com o pendrive de controle.
    pub control_matched: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub stats: Stats,
    /// Havia pendrive de controle.
    pub with_control: bool,
}

impl Report {
    pub(crate) fn add(
        &mut self,
        severity: Severity,
        file: &str,
        field: impl Into<String>,
        expected: impl Into<String>,
        found: impl fmt::Display,
    ) {
        self.findings.push(Finding {
            severity,
            file: file.to_string(),
            field: field.into(),
            expected: expected.into(),
            found: found.to_string(),
        });
    }

    pub(crate) fn error(
        &mut self,
        file: &str,
        field: impl Into<String>,
        expected: impl Into<String>,
        found: impl fmt::Display,
    ) {
        self.add(Severity::Error, file, field, expected, found);
    }

    pub(crate) fn warn(
        &mut self,
        file: &str,
        field: impl Into<String>,
        expected: impl Into<String>,
        found: impl fmt::Display,
    ) {
        self.add(Severity::Warning, file, field, expected, found);
    }

    #[must_use]
    pub fn errors(&self) -> usize {
        self.count(Severity::Error)
    }

    #[must_use]
    pub fn warnings(&self) -> usize {
        self.count(Severity::Warning)
    }

    fn count(&self, s: Severity) -> usize {
        self.findings.iter().filter(|f| f.severity == s).count()
    }

    /// Sem nenhum erro (avisos não reprovam).
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.errors() == 0
    }

    /// Relatório legível: uma linha por divergência (arquivo, campo, esperado × encontrado),
    /// mostrando no máximo `limit` por gravidade (`None` = todas).
    #[must_use]
    pub fn render(&self, limit: Option<usize>) -> String {
        let mut out = String::new();
        let s = self.stats;
        let _ = writeln!(
            out,
            "Conferido: {} páginas do export.pdb · {} faixas · {} arquivos de análise{}",
            s.pdb_pages,
            s.tracks,
            s.anlz_files,
            if self.with_control {
                format!(" · {} faixas casadas com o controle", s.control_matched)
            } else {
                " · sem pendrive de controle (valem as regras do formato)".to_string()
            }
        );
        for sev in [Severity::Error, Severity::Warning] {
            let list: Vec<&Finding> = self.findings.iter().filter(|f| f.severity == sev).collect();
            if list.is_empty() {
                continue;
            }
            let title = if sev == Severity::Error {
                "ERROS"
            } else {
                "AVISOS"
            };
            let _ = writeln!(out, "\n{title} ({})", list.len());
            for f in list.iter().take(limit.unwrap_or(usize::MAX)) {
                let _ = writeln!(
                    out,
                    "  {} · {}: esperado {} · encontrado {}",
                    f.file, f.field, f.expected, f.found
                );
            }
            if let Some(l) = limit
                && list.len() > l
            {
                let _ = writeln!(out, "  … e mais {}", list.len() - l);
            }
        }
        let _ = writeln!(
            out,
            "\n{}",
            if self.is_ok() {
                "Aprovado: nenhum erro estrutural."
            } else {
                "REPROVADO: não leve este pendrive ao aparelho."
            }
        );
        out
    }
}

/// Confere o pendrive. `control` é um pendrive exportado pelo Rekordbox com as mesmas faixas
/// (opcional).
pub fn validate(vol: &mut dyn Volume, control: Option<&mut dyn Volume>) -> Report {
    let mut report = Report::default();

    let pdb_bytes = read_optional(vol, PDB_PATH, &mut report);
    let db_bytes = read_optional(vol, ONE_LIBRARY_PATH, &mut report);
    if pdb_bytes.is_none() && db_bytes.is_none() {
        report.error(
            PDB_PATH,
            "banco",
            "export.pdb ou exportLibrary.db",
            "nenhum dos dois",
        );
        return report;
    }

    let pdb = pdb_bytes
        .as_deref()
        .and_then(|b| pdb::check(b, PDB_PATH, &mut report));
    let db: Option<ExportLibrary> = db_bytes.as_deref().and_then(|b| {
        read_export_library(b)
            .map_err(|e| {
                report.error(
                    ONE_LIBRARY_PATH,
                    "arquivo",
                    "SQLCipher 4 legível, no esquema esperado",
                    e,
                );
            })
            .ok()
    });

    if let (Some(p), Some(d)) = (&pdb, &db) {
        cross_banks(p, d, &mut report);
    }

    let pdb_tracks: Vec<&Track> = pdb
        .as_ref()
        .map_or_else(Vec::new, |p| p.tracks.iter().collect());
    report.stats.tracks = pdb_tracks
        .len()
        .max(db.as_ref().map_or(0, |d| d.tracks.len()));
    // Faixas a conferir nos arquivos: as do `export.pdb`; sem ele, as do `exportLibrary.db`.
    let targets: Vec<Target> = if pdb_tracks.is_empty() {
        db.as_ref().map_or_else(Vec::new, |d| {
            d.tracks
                .iter()
                .map(|t| Target {
                    id: t.id,
                    audio: t.file_path.clone(),
                    analyze: t.analyze_path.clone(),
                    duration_secs: t.duration_secs,
                    file_size: t.file_size,
                })
                .collect()
        })
    } else {
        pdb_tracks
            .iter()
            .map(|t| Target {
                id: t.id,
                audio: t.file_path().to_string(),
                analyze: t.analyze_path().to_string(),
                duration_secs: t.duration_secs,
                file_size: t.file_size,
            })
            .collect()
    };

    // Capas citadas pelos bancos: cada uma precisa existir nos dois tamanhos (a falta de capa em
    // si não é erro: faixa sem capa é válida).
    if let Some(lib) = db.clone().or_else(|| {
        pdb.as_ref()
            .and_then(|p| p.library.as_ref())
            .map(crate::pdb::library::ReadLibrary::to_export_library)
    }) {
        check_artwork(vol, &lib, &mut report);
    }

    let mut anlz_by_track: BTreeMap<u32, anlz::TrackAnlz> = BTreeMap::new();
    for t in &targets {
        if let Some(a) = check_track_files(vol, t, &mut report) {
            anlz_by_track.insert(t.id, a);
        }
    }

    if let Some(ctrl) = control {
        report.with_control = true;
        control::compare(ctrl, pdb.as_ref(), &pdb_tracks, &anlz_by_track, &mut report);
    } else if let Some(p) = &pdb {
        control::check_reference_rules(p, &mut report);
    }
    report
}

/// Confere cada capa citada: `aN.jpg` 80×80 e `aN_m.jpg` 240×240, JPEG legível.
fn check_artwork(vol: &mut dyn Volume, lib: &ExportLibrary, r: &mut Report) {
    let paths: std::collections::BTreeSet<&str> = lib
        .tracks
        .iter()
        .filter_map(|t| t.artwork_path.as_deref())
        .collect();
    for small in paths {
        for (path, side) in [
            (small.to_owned(), crate::artwork::SMALL_SIZE),
            (
                crate::artwork::medium_path(small),
                crate::artwork::MEDIUM_SIZE,
            ),
        ] {
            let rel = path.trim_start_matches('/');
            let what = format!("JPEG {side}×{side}");
            match vol.read(rel) {
                Err(e) => r.error(rel, "capa", &what, e),
                Ok(bytes) => {
                    let found = image::ImageReader::new(std::io::Cursor::new(&bytes))
                        .with_guessed_format()
                        .ok()
                        .filter(|rd| rd.format() == Some(image::ImageFormat::Jpeg))
                        .and_then(|rd| rd.into_dimensions().ok());
                    if found != Some((side, side)) {
                        let got = found.map_or_else(
                            || "não é JPEG legível".to_owned(),
                            |(w, h)| format!("{w}×{h}"),
                        );
                        r.error(rel, "capa", &what, got);
                    }
                }
            }
        }
    }
}

/// Faixa a conferir nos arquivos do pendrive.
struct Target {
    id: u32,
    audio: String,
    analyze: String,
    duration_secs: u16,
    file_size: u32,
}

fn read_optional(vol: &mut dyn Volume, path: &str, report: &mut Report) -> Option<Vec<u8>> {
    match vol.read(path) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => {
            report.error(path, "arquivo", "legível", e);
            None
        }
    }
}

/// `export.pdb` × `exportLibrary.db`: o aparelho usa um ou outro, então precisam contar a mesma
/// história (spec §14.2.8: os dois recebem a mesma `ExportLibrary`).
fn cross_banks(p: &pdb::PdbCheck, d: &ExportLibrary, r: &mut Report) {
    let Some(lib) = &p.library else { return };
    let a = lib.to_export_library();
    let file = "export.pdb × exportLibrary.db";
    if a.tracks.len() != d.tracks.len() {
        r.error(
            file,
            "quantidade de faixas",
            d.tracks.len().to_string(),
            a.tracks.len(),
        );
    }
    let by_id: BTreeMap<u32, &crate::model::ExportTrack> =
        d.tracks.iter().map(|t| (t.id, t)).collect();
    for t in &a.tracks {
        let Some(o) = by_id.get(&t.id) else {
            r.error(
                file,
                format!("faixa {}", t.id),
                "existir nos dois",
                "só no export.pdb",
            );
            continue;
        };
        if t.file_path != o.file_path {
            r.error(
                file,
                format!("faixa {} · caminho do áudio", t.id),
                &o.file_path,
                &t.file_path,
            );
        }
        if t.analyze_path != o.analyze_path {
            r.error(
                file,
                format!("faixa {} · caminho da análise", t.id),
                &o.analyze_path,
                &t.analyze_path,
            );
        }
        if t.title != o.title {
            r.warn(file, format!("faixa {} · título", t.id), &o.title, &t.title);
        }
    }
    let shape = |l: &ExportLibrary| -> Vec<(u32, u32, bool, Vec<u32>)> {
        l.playlists
            .iter()
            .map(|p| (p.id, p.parent_id, p.is_folder, p.track_ids.clone()))
            .collect()
    };
    if shape(&a) != shape(d) {
        r.error(
            file,
            "playlists (ids, pais, faixas e ordem)",
            format!("{} playlists", d.playlists.len()),
            format!("{} playlists, conteúdo diferente", a.playlists.len()),
        );
    }
}

/// Áudio, `PPTH` e arquivos de análise de uma faixa.
fn check_track_files(vol: &mut dyn Volume, t: &Target, r: &mut Report) -> Option<anlz::TrackAnlz> {
    let label = format!("faixa {}", t.id);
    if !t.audio.starts_with('/') {
        r.error(&label, "caminho do áudio", "começar por /", &t.audio);
    }
    match vol.size(t.audio.trim_start_matches('/')) {
        None => r.error(
            &label,
            "áudio",
            format!("existir em {}", t.audio),
            "não existe",
        ),
        Some(sz) if t.file_size != 0 && sz != u64::from(t.file_size) => {
            r.warn(&label, "tamanho do áudio", t.file_size.to_string(), sz);
        }
        Some(_) => {}
    }

    // A pasta de análise sai do hash do caminho do áudio (`Real`); `ANLZ0001`… só em colisão.
    let want_dir = analysis_dir("PIONEER", &t.audio);
    let dir = t.analyze.rsplit_once('/').map_or("", |(d, _)| d);
    if dir != want_dir {
        r.error(
            &label,
            "pasta da análise",
            want_dir.clone(),
            if t.analyze.is_empty() {
                "(vazio)"
            } else {
                &t.analyze
            },
        );
    }
    let file_name = t.analyze.rsplit_once('/').map_or("", |(_, f)| f);
    let stem = file_name.strip_suffix(".DAT").unwrap_or("");
    if !stem.starts_with("ANLZ") || stem.len() != 8 {
        r.error(&label, "arquivo da análise", "ANLZ0000.DAT", file_name);
        return None;
    }

    let mut out = anlz::TrackAnlz::default();
    for (ext, kind) in [
        ("DAT", anlz::Kind::Dat),
        ("EXT", anlz::Kind::Ext),
        ("2EX", anlz::Kind::Ex2),
    ] {
        let path = format!("{dir}/{stem}.{ext}")
            .trim_start_matches('/')
            .to_string();
        match vol.read(&path) {
            Ok(bytes) => {
                r.stats.anlz_files += 1;
                let parsed = anlz::check(&bytes, &path, kind, &t.audio, t.duration_secs, r);
                out.set(kind, parsed);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // O `.2EX` só existe para os aparelhos mais novos; os outros são obrigatórios.
                if kind == anlz::Kind::Ex2 {
                    r.warn(
                        &path,
                        "arquivo",
                        "ANLZ0000.2EX (aparelhos NXS2 e novos)",
                        "ausente",
                    );
                } else {
                    r.error(&path, "arquivo", "existir", "ausente");
                }
            }
            Err(e) => r.error(&path, "arquivo", "legível", e),
        }
    }
    Some(out)
}
