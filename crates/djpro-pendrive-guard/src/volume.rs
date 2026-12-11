//! Preparar e abrir um Pendrive DJPro (spec §14.2.8).
//!
//! - [`prepare`] marca um pendrive **novo**: sistema de arquivos aceito, nenhum vestígio do
//!   Rekordbox, e só então grava `.djpro/pendrive.json`. É a **única** coisa que cria; `PIONEER` e
//!   `Contents` vêm depois, na aplicação (spec: além delas, nada mais na raiz além de `.djpro/`).
//! - [`open`] só **lê**: confere o marcador assinado. Pendrive sem marcador, ou com marcador que
//!   não confere, nunca é aberto (o DJPro só explica o motivo).
//!
//! Depois de preparado, o pendrive pode ter `PIONEER` e `Contents`, então [`open`] não procura
//! vestígios: o que vale é o marcador.

use std::path::{Path, PathBuf};

use crate::filesystem::FileSystem;
use crate::key::PendriveKey;
use crate::marker::{DJPRO_DIR, MARKER_FILE, Marker, MarkerError};
use crate::traces;

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error("o caminho não é uma pasta")]
    NotADirectory,
    #[error("sistema de arquivos não suportado: {0:?}")]
    UnsupportedFileSystem(FileSystem),
    #[error("o pendrive já passou pelo Rekordbox: {0:?}")]
    RekordboxTraces(Vec<String>),
    #[error("o pendrive já tem a pasta do DJPro")]
    AlreadyPrepared,
    #[error(transparent)]
    Marker(#[from] MarkerError),
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
}

impl PrepareError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotADirectory => "pendrive-not-a-directory",
            Self::UnsupportedFileSystem(_) => "pendrive-filesystem",
            Self::RekordboxTraces(_) => "pendrive-rekordbox-traces",
            Self::AlreadyPrepared => "pendrive-already-prepared",
            Self::Marker(e) => e.code(),
            Self::Io(_) => "io",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("o pendrive não tem marcador do DJPro")]
    NoMarker,
    #[error(transparent)]
    Marker(#[from] MarkerError),
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
}

impl OpenError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoMarker => "pendrive-no-marker",
            Self::Marker(e) => e.code(),
            Self::Io(_) => "io",
        }
    }
}

/// Caminho do marcador de um pendrive.
#[must_use]
pub fn marker_path(root: &Path) -> PathBuf {
    root.join(DJPRO_DIR).join(MARKER_FILE)
}

/// Prepara um pendrive novo: confere tudo e grava o marcador assinado.
///
/// `created` é `AAAA-MM-DD`. Nada é gravado se alguma conferência falhar.
///
/// # Errors
///
/// Veja [`PrepareError`].
pub fn prepare(
    root: &Path,
    filesystem: &FileSystem,
    key: &PendriveKey,
    djpro_version: &str,
    created: &str,
) -> Result<Marker, PrepareError> {
    if !root.is_dir() {
        return Err(PrepareError::NotADirectory);
    }
    if !filesystem.is_supported() {
        return Err(PrepareError::UnsupportedFileSystem(filesystem.clone()));
    }
    let dir = root.join(DJPRO_DIR);
    // Qualquer coisa com esse nome (pasta, arquivo, vínculo) é recusada, nunca reaproveitada.
    if std::fs::symlink_metadata(&dir).is_ok() {
        return Err(PrepareError::AlreadyPrepared);
    }
    let found = traces::find(root)?;
    if !found.is_empty() {
        return Err(PrepareError::RekordboxTraces(found));
    }
    let marker = Marker::new(djpro_version, created);
    let json = marker.to_json(key)?;

    std::fs::create_dir(&dir)?;
    let write = || -> std::io::Result<()> {
        let tmp = dir.join(format!("{MARKER_FILE}.tmp"));
        crate::durable::write_file(&tmp, json.as_bytes())?;
        std::fs::rename(&tmp, dir.join(MARKER_FILE))?;
        crate::durable::sync_dir(&dir)?;
        crate::durable::sync_dir(root)
    };
    if let Err(e) = write() {
        // Só o que acabamos de criar: a pasta nova e o temporário dela.
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e.into());
    }
    hide(&dir);
    Ok(marker)
}

/// Abre um Pendrive DJPro: só lê e confere o marcador.
///
/// # Errors
///
/// Veja [`OpenError`]. Nunca altera nada no pendrive.
pub fn open(root: &Path, key: &PendriveKey) -> Result<Marker, OpenError> {
    let text = match std::fs::read_to_string(marker_path(root)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(OpenError::NoMarker),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            return Err(MarkerError::Unreadable.into());
        }
        Err(e) => return Err(e.into()),
    };
    Ok(Marker::from_json(&text, key)?)
}

/// No Windows, `.djpro` não fica oculta só pelo ponto: marca o atributo (sem falhar se não der).
#[cfg(windows)]
fn hide(dir: &Path) {
    let _ = std::process::Command::new("attrib")
        .arg("+h")
        .arg(dir)
        .output();
}

#[cfg(not(windows))]
fn hide(_dir: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::KEY_LEN;

    fn key(n: u8) -> PendriveKey {
        PendriveKey::from_bytes([n; KEY_LEN])
    }

    fn names(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn prepare_ok(root: &Path) -> Marker {
        prepare(root, &FileSystem::ExFat, &key(1), "0.1.6", "2026-12-07").unwrap()
    }

    #[test]
    fn prepare_creates_only_the_djpro_folder_in_the_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("minhas-fotos.zip"), b"x").unwrap();
        let marker = prepare_ok(dir.path());
        assert_eq!(names(dir.path()), [".djpro", "minhas-fotos.zip"]);
        assert_eq!(names(&dir.path().join(".djpro")), ["pendrive.json"]);
        assert_eq!(open(dir.path(), &key(1)).unwrap(), marker);
    }

    #[test]
    fn prepare_refuses_pendrives_that_went_through_rekordbox() {
        for trace in ["PIONEER", "contents", "export.pdb"] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir(dir.path().join(trace)).unwrap();
            let err = prepare(
                dir.path(),
                &FileSystem::Fat32,
                &key(1),
                "0.1.6",
                "2026-12-07",
            )
            .unwrap_err();
            assert_eq!(err.code(), "pendrive-rekordbox-traces", "{trace}");
            // Nada foi criado.
            assert_eq!(names(dir.path()), [trace]);
        }
    }

    #[test]
    fn prepare_refuses_unsupported_filesystems_and_non_directories() {
        let dir = tempfile::tempdir().unwrap();
        let err = prepare(
            dir.path(),
            &FileSystem::parse("NTFS"),
            &key(1),
            "0.1.6",
            "2026-12-07",
        )
        .unwrap_err();
        assert_eq!(err.code(), "pendrive-filesystem");
        assert_eq!(names(dir.path()), Vec::<String>::new());

        let file = dir.path().join("arquivo");
        std::fs::write(&file, b"x").unwrap();
        let err = prepare(&file, &FileSystem::ExFat, &key(1), "0.1.6", "2026-12-07").unwrap_err();
        assert_eq!(err.code(), "pendrive-not-a-directory");
    }

    #[test]
    fn prepare_never_touches_an_existing_djpro_folder() {
        let dir = tempfile::tempdir().unwrap();
        prepare_ok(dir.path());
        let before = std::fs::read(marker_path(dir.path())).unwrap();
        let err = prepare(
            dir.path(),
            &FileSystem::ExFat,
            &key(2),
            "0.1.6",
            "2026-12-08",
        )
        .unwrap_err();
        assert_eq!(err.code(), "pendrive-already-prepared");
        assert_eq!(std::fs::read(marker_path(dir.path())).unwrap(), before);

        // Um arquivo qualquer chamado .djpro também é recusado, sem ser sobrescrito.
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join(".djpro"), b"meu").unwrap();
        assert_eq!(
            prepare(
                other.path(),
                &FileSystem::ExFat,
                &key(1),
                "0.1.6",
                "2026-12-07"
            )
            .unwrap_err()
            .code(),
            "pendrive-already-prepared"
        );
        assert_eq!(std::fs::read(other.path().join(".djpro")).unwrap(), b"meu");
    }

    #[test]
    fn a_prepared_pendrive_still_opens_after_pioneer_and_contents_appear() {
        let dir = tempfile::tempdir().unwrap();
        let marker = prepare_ok(dir.path());
        std::fs::create_dir(dir.path().join("PIONEER")).unwrap();
        std::fs::create_dir(dir.path().join("Contents")).unwrap();
        assert_eq!(open(dir.path(), &key(1)).unwrap(), marker);
    }

    #[test]
    fn open_refuses_without_marker_with_another_key_or_edited() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            open(dir.path(), &key(1)).unwrap_err().code(),
            "pendrive-no-marker"
        );

        prepare_ok(dir.path());
        assert_eq!(
            open(dir.path(), &key(2)).unwrap_err().code(),
            "pendrive-marker-signature"
        );

        let path = marker_path(dir.path());
        let edited = std::fs::read_to_string(&path)
            .unwrap()
            .replace("0.1.6", "0.9.9");
        std::fs::write(&path, edited).unwrap();
        assert_eq!(
            open(dir.path(), &key(1)).unwrap_err().code(),
            "pendrive-marker-signature"
        );

        std::fs::write(&path, b"\xff\xfe").unwrap();
        assert_eq!(
            open(dir.path(), &key(1)).unwrap_err().code(),
            "pendrive-marker-unreadable"
        );
    }

    #[test]
    fn open_does_not_write_anything() {
        let dir = tempfile::tempdir().unwrap();
        prepare_ok(dir.path());
        let before = std::fs::read(marker_path(dir.path())).unwrap();
        open(dir.path(), &key(1)).unwrap();
        assert_eq!(std::fs::read(marker_path(dir.path())).unwrap(), before);
        assert_eq!(names(dir.path()), [".djpro"]);
    }
}
