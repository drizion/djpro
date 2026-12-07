//! Prévia do "Aplicar no pendrive": o que seria adicionado, substituído e descartado.
//!
//! Nada é gravado aqui. O plano compara o que o DJPro quer no pendrive (`Desired`) com o que há lá
//! e com o manifesto do que o DJPro já gravou. Regras (spec §14.2.8):
//!
//! - só entram caminhos sob `PIONEER/` e `Contents/` (o DJPro não cria mais nada na raiz);
//! - arquivo em `Contents/` que já existe, **não está no manifesto** e é diferente é do DJ: vira
//!   conflito e o plano é recusado (nunca se sobrescreve);
//! - em `PIONEER/` (bancos e análises, que o DJPro gera e o Rekordbox também regrava ao tocar o
//!   pendrive) o arquivo diferente é **substituído**, com cópia no backup: o estado do DJPro vale e
//!   o que o Rekordbox gravou fica guardado para desfazer;
//! - o pendrive ter mudado fora do DJPro **não impede** o plano: só é sinalizado em
//!   [`Plan::external_changes`] para a tela avisar;
//! - o que o DJPro gravou antes e não é mais desejado vai para `.djpro/trash/`, nunca é apagado;
//! - arquivo maior que o limite do sistema de arquivos recusa o plano antes de copiar.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::filesystem::FileSystem;
use crate::key::PendriveKey;
use crate::volume::{OpenError, open};

use super::manifest::{self, MANAGED_ROOTS};

/// Um arquivo cujo conteúdo o DJPro já tem em memória (bancos, análises).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesiredFile {
    /// Relativo à raiz do pendrive, com `/`.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Um arquivo que vem de outro lugar (áudio da biblioteca).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesiredCopy {
    pub from: PathBuf,
    /// Relativo à raiz do pendrive, com `/`.
    pub to: String,
}

/// Tudo que o pendrive deve conter, do ponto de vista do DJPro.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desired {
    pub files: Vec<DesiredFile>,
    pub copies: Vec<DesiredCopy>,
}

/// De onde vêm os bytes de uma mudança.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Bytes(Vec<u8>),
    File(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Add,
    /// O arquivo existe, foi gravado pelo DJPro e será trocado (o antigo vai para o backup).
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub kind: ChangeKind,
    pub source: Source,
    pub size: u64,
}

/// O que vai acontecer ao aplicar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub changes: Vec<Change>,
    /// Arquivos do DJPro que saem do pendrive (vão para `.djpro/trash/`).
    pub trash: Vec<String>,
    /// Quantos arquivos já estavam como deveriam.
    pub unchanged: usize,
    /// Total a gravar (soma dos tamanhos das mudanças).
    pub bytes_to_write: u64,
    /// Todos os arquivos desejados e seus tamanhos: vira o novo manifesto.
    pub(crate) desired_sizes: BTreeMap<String, u64>,
    /// Impressão digital do pendrive quando o plano foi feito.
    pub(crate) fingerprint: String,
    /// O pendrive mudou fora do DJPro desde a última vez que o DJPro o viu (por exemplo, o
    /// Rekordbox regravou o banco ao tocar). Só aviso: o plano vale mesmo assim.
    pub(crate) external_changes: bool,
}

impl Plan {
    /// Não há nada a fazer.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.trash.is_empty()
    }

    /// Impressão digital do pendrive no momento do plano (para registrar na cópia de trabalho).
    #[must_use]
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// O pendrive foi alterado fora do DJPro desde a última vez (ex.: Rekordbox). Não bloqueia.
    #[must_use]
    pub fn external_changes(&self) -> bool {
        self.external_changes
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("caminho não permitido: {0}")]
    UnsafePath(String),
    #[error("caminho repetido: {0}")]
    Duplicate(String),
    #[error("arquivo de origem inexistente: {0}")]
    SourceMissing(PathBuf),
    #[error("arquivos do DJ no caminho: {0:?}")]
    Conflicts(Vec<String>),
    #[error("arquivos grandes demais para o sistema de arquivos: {0:?}")]
    TooLarge(Vec<String>),
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
}

impl PlanError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Open(e) => e.code(),
            Self::UnsafePath(_) => "pendrive-unsafe-path",
            Self::Duplicate(_) => "pendrive-duplicate-path",
            Self::SourceMissing(_) => "pendrive-source-missing",
            Self::Conflicts(_) => "pendrive-conflicts",
            Self::TooLarge(_) => "pendrive-too-large",
            Self::Io(_) => "io",
        }
    }
}

/// Confere que o caminho está sob `PIONEER/` ou `Contents/`, sem `..`, vazios ou separadores
/// estranhos.
pub(super) fn check_path(path: &str) -> Result<(), PlanError> {
    let bad = || PlanError::UnsafePath(path.to_owned());
    let mut parts = path.split('/');
    if !parts.next().is_some_and(|top| MANAGED_ROOTS.contains(&top)) {
        return Err(bad());
    }
    let mut count = 0;
    for part in parts {
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.contains(['\\', ':'])
            || part.chars().any(char::is_control)
        {
            return Err(bad());
        }
        count += 1;
    }
    if count == 0 { Err(bad()) } else { Ok(()) }
}

fn same_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    Ok(std::fs::metadata(path)?.len() == bytes.len() as u64 && std::fs::read(path)? == bytes)
}

/// Arquivos em `Contents/` que **não são do DJPro** (não estão no manifesto): o DJ os colocou lá.
/// Caminhos relativos à raiz, com `/`. Servem para o compositor escolher outro nome para um áudio
/// que cairia em cima deles; nada é lido nem alterado.
///
/// # Errors
///
/// Se o pendrive não for um Pendrive DJPro aberto por esta chave, ou em erro de leitura.
pub fn foreign_audio(root: &Path, key: &PendriveKey) -> Result<Vec<String>, PlanError> {
    open(root, key)?;
    let previous = manifest::load(root)?;
    let mut found = Vec::new();
    if root.join("Contents").is_dir() {
        manifest::walk(&root.join("Contents"), "Contents", &mut found)?;
    }
    Ok(found
        .into_iter()
        .map(|(path, _)| path)
        .filter(|path| !previous.files.contains_key(path))
        .collect())
}

/// Monta a prévia.
///
/// `expected_fingerprint` é a impressão digital registrada na última vez que o DJPro viu o
/// pendrive; se for dada e não conferir, o plano sai normalmente com
/// [`Plan::external_changes`] ligado (aviso, nunca bloqueio).
///
/// # Errors
///
/// Veja [`PlanError`].
pub fn plan(
    root: &Path,
    key: &PendriveKey,
    filesystem: &FileSystem,
    desired: &Desired,
    expected_fingerprint: Option<&str>,
) -> Result<Plan, PlanError> {
    open(root, key)?;
    let fingerprint = manifest::fingerprint(root)?;
    let external_changes = expected_fingerprint.is_some_and(|expected| expected != fingerprint);
    let previous = manifest::load(root)?;

    let mut seen = BTreeSet::new();
    let mut changes = Vec::new();
    let mut conflicts = Vec::new();
    let mut too_large = Vec::new();
    let mut desired_sizes = BTreeMap::new();
    let mut unchanged = 0;

    let entries = desired
        .files
        .iter()
        .map(|f| (f.path.as_str(), Source::Bytes(f.bytes.clone())))
        .chain(
            desired
                .copies
                .iter()
                .map(|c| (c.to.as_str(), Source::File(c.from.clone()))),
        );
    for (path, source) in entries {
        check_path(path)?;
        // O FAT não diferencia maiúsculas: dois caminhos que só diferem nisso são o mesmo.
        if !seen.insert(path.to_lowercase()) {
            return Err(PlanError::Duplicate(path.to_owned()));
        }
        let size = match &source {
            Source::Bytes(bytes) => bytes.len() as u64,
            Source::File(from) => std::fs::metadata(from)
                .map_err(|_| PlanError::SourceMissing(from.clone()))?
                .len(),
        };
        if filesystem.max_file_size().is_some_and(|max| size > max) {
            too_large.push(path.to_owned());
        }
        desired_sizes.insert(path.to_owned(), size);

        let target = root.join(path);
        let Ok(meta) = std::fs::symlink_metadata(&target) else {
            changes.push(Change {
                path: path.to_owned(),
                kind: ChangeKind::Add,
                source,
                size,
            });
            continue;
        };
        let identical = meta.is_file()
            && match &source {
                Source::Bytes(bytes) => same_bytes(&target, bytes)?,
                // Áudio: mesmo tamanho basta (como na exportação incremental).
                Source::File(_) => meta.len() == size,
            };
        if identical {
            unchanged += 1;
        } else if meta.is_file()
            && (previous.files.contains_key(path) || path.starts_with("PIONEER/"))
        {
            changes.push(Change {
                path: path.to_owned(),
                kind: ChangeKind::Replace,
                source,
                size,
            });
        } else {
            conflicts.push(path.to_owned());
        }
    }
    if !conflicts.is_empty() {
        return Err(PlanError::Conflicts(conflicts));
    }
    if !too_large.is_empty() {
        return Err(PlanError::TooLarge(too_large));
    }

    let trash = previous
        .files
        .keys()
        .filter(|path| !seen.contains(&path.to_lowercase()))
        .filter(|path| std::fs::symlink_metadata(root.join(path)).is_ok_and(|m| m.is_file()))
        .cloned()
        .collect();
    let bytes_to_write = changes.iter().map(|c| c.size).sum();
    Ok(Plan {
        changes,
        trash,
        unchanged,
        bytes_to_write,
        desired_sizes,
        fingerprint,
        external_changes,
    })
}

#[cfg(test)]
mod tests {
    use super::super::testutil::{key, prepared};
    use super::*;

    fn file(path: &str, bytes: &[u8]) -> DesiredFile {
        DesiredFile {
            path: path.to_owned(),
            bytes: bytes.to_vec(),
        }
    }

    fn desired(files: Vec<DesiredFile>) -> Desired {
        Desired {
            files,
            copies: Vec::new(),
        }
    }

    fn plan_for(root: &Path, desired: &Desired) -> Result<Plan, PlanError> {
        plan(root, &key(), &FileSystem::ExFat, desired, None)
    }

    #[test]
    fn first_plan_adds_everything() {
        let dir = prepared();
        let p = plan_for(
            dir.path(),
            &desired(vec![
                file("PIONEER/rekordbox/export.pdb", b"aaa"),
                file("PIONEER/USBANLZ/P001/00000001/ANLZ0000.DAT", b"bb"),
            ]),
        )
        .unwrap();
        assert_eq!(p.changes.len(), 2);
        assert!(p.changes.iter().all(|c| c.kind == ChangeKind::Add));
        assert_eq!(p.bytes_to_write, 5);
        assert_eq!(p.trash, Vec::<String>::new());
        assert!(!p.is_empty());
    }

    #[test]
    fn audio_copies_come_from_a_source_file() {
        let dir = prepared();
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("a.mp3"), b"12345").unwrap();
        let p = plan_for(
            dir.path(),
            &Desired {
                files: Vec::new(),
                copies: vec![DesiredCopy {
                    from: src.path().join("a.mp3"),
                    to: "Contents/A/a.mp3".into(),
                }],
            },
        )
        .unwrap();
        assert_eq!(p.changes[0].size, 5);
        assert!(matches!(p.changes[0].source, Source::File(_)));

        let missing = plan_for(
            dir.path(),
            &Desired {
                files: Vec::new(),
                copies: vec![DesiredCopy {
                    from: src.path().join("nao-existe.mp3"),
                    to: "Contents/A/b.mp3".into(),
                }],
            },
        );
        assert_eq!(missing.unwrap_err().code(), "pendrive-source-missing");
    }

    #[test]
    fn rejects_paths_outside_the_managed_folders() {
        let dir = prepared();
        for path in [
            "Fotos/a.jpg",
            "arquivo.txt",
            ".djpro/pendrive.json",
            "PIONEER",
            "PIONEER/../x",
            "PIONEER//x",
            "/PIONEER/x",
            "PIONEER\\x",
            "Contents/C:/x",
            "pioneer/x",
        ] {
            let err = plan_for(dir.path(), &desired(vec![file(path, b"x")])).unwrap_err();
            assert_eq!(err.code(), "pendrive-unsafe-path", "{path}");
        }
    }

    #[test]
    fn duplicate_paths_ignoring_case_are_rejected() {
        let dir = prepared();
        let err = plan_for(
            dir.path(),
            &desired(vec![
                file("Contents/A/x.mp3", b"1"),
                file("Contents/a/X.MP3", b"2"),
            ]),
        )
        .unwrap_err();
        assert_eq!(err.code(), "pendrive-duplicate-path");
    }

    #[test]
    fn a_file_that_is_not_ours_is_a_conflict_and_nothing_is_planned() {
        let dir = prepared();
        let target = dir.path().join("Contents/A");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("x.mp3"), b"do DJ").unwrap();
        let err = plan_for(
            dir.path(),
            &desired(vec![file("Contents/A/x.mp3", b"novo")]),
        )
        .unwrap_err();
        assert!(matches!(&err, PlanError::Conflicts(c) if c == &["Contents/A/x.mp3"]));
        assert_eq!(std::fs::read(target.join("x.mp3")).unwrap(), b"do DJ");

        // Idêntico ao que queremos: não é conflito, só já está lá.
        let ok = plan_for(
            dir.path(),
            &desired(vec![file("Contents/A/x.mp3", b"do DJ")]),
        )
        .unwrap();
        assert_eq!(ok.unchanged, 1);
        assert!(ok.is_empty());
    }

    #[test]
    fn foreign_audio_lists_only_files_the_djpro_did_not_write() {
        let dir = prepared();
        let folder = dir.path().join("Contents/A");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("do-dj.mp3"), b"dj").unwrap();
        std::fs::write(folder.join("nosso.mp3"), b"nosso").unwrap();
        let mut manifest = manifest::Manifest::default();
        manifest.files.insert("Contents/A/nosso.mp3".into(), 5);
        manifest::save(dir.path(), &manifest).unwrap();

        let found = foreign_audio(dir.path(), &key()).unwrap();
        assert_eq!(found, ["Contents/A/do-dj.mp3"]);
    }

    #[test]
    fn oversized_files_are_refused_on_fat32_only() {
        let dir = prepared();
        let src = tempfile::tempdir().unwrap();
        let big = src.path().join("grande.wav");
        // Arquivo esparso de 4 GiB + 1 byte: só o tamanho importa para o plano.
        let file = std::fs::File::create(&big).unwrap();
        if file.set_len(u64::from(u32::MAX) + 1).is_err() {
            return;
        }
        drop(file);
        let desired = Desired {
            files: Vec::new(),
            copies: vec![DesiredCopy {
                from: big,
                to: "Contents/A/grande.wav".into(),
            }],
        };
        let err = plan(dir.path(), &key(), &FileSystem::Fat32, &desired, None).unwrap_err();
        assert!(matches!(&err, PlanError::TooLarge(p) if p == &["Contents/A/grande.wav"]));
        assert!(plan(dir.path(), &key(), &FileSystem::ExFat, &desired, None).is_ok());
    }

    #[test]
    fn the_plan_requires_a_prepared_pendrive() {
        let bare = tempfile::tempdir().unwrap();
        let err = plan_for(bare.path(), &desired(vec![])).unwrap_err();
        assert_eq!(err.code(), "pendrive-no-marker");
    }

    #[test]
    fn rekordbox_rewriting_the_library_is_a_warning_not_a_block() {
        let dir = prepared();
        let first = plan_for(dir.path(), &desired(vec![])).unwrap();
        let fingerprint = first.fingerprint().to_owned();
        let wanted = desired(vec![file("PIONEER/rekordbox/export.pdb", b"djpro")]);
        let again = |expected: &str| {
            plan(
                dir.path(),
                &key(),
                &FileSystem::ExFat,
                &wanted,
                Some(expected),
            )
            .unwrap()
        };
        assert!(!again(&fingerprint).external_changes());

        // O Rekordbox grava o banco por cima (arquivo que o DJPro não tinha no manifesto).
        std::fs::create_dir_all(dir.path().join("PIONEER/rekordbox")).unwrap();
        std::fs::write(dir.path().join("PIONEER/rekordbox/export.pdb"), b"rb").unwrap();
        let p = again(&fingerprint);
        assert!(p.external_changes());
        // O estado do DJPro vale: o banco do Rekordbox é substituído (e vai para o backup).
        assert_eq!(p.changes.len(), 1);
        assert_eq!(p.changes[0].kind, ChangeKind::Replace);
        assert!(!p.is_empty());
    }
}
