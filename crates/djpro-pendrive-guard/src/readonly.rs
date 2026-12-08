//! Leitura **somente leitura** de um pendrive exportado pelo Rekordbox (spec §14.2.9,
//! experimental).
//!
//! É a exceção de leitura ao princípio 1: o DJPro pode *ler* a Device Library de um pendrive
//! que já passou pelo Rekordbox, para trazer faixas, cues, grades e playlists. Esta API **não
//! tem nenhuma função de escrita**: só devolve bytes de arquivos dentro de `PIONEER/` e
//! `Contents/`, sem seguir `..` nem vínculos que saiam do pendrive. O chamador decide se o
//! recurso experimental está ligado.

use std::path::{Component, Path, PathBuf};

/// Pasta com a biblioteca e as análises.
const PIONEER: &str = "PIONEER";

#[derive(Debug, thiserror::Error)]
pub enum ReadOnlyError {
    #[error("o caminho não é uma pasta")]
    NotADirectory,
    #[error("o pendrive não tem biblioteca do Rekordbox (PIONEER/rekordbox)")]
    NoLibrary,
    #[error("caminho fora do pendrive ou de PIONEER/Contents")]
    OutsideAllowed,
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
}

impl ReadOnlyError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotADirectory => "pendrive-not-a-directory",
            Self::NoLibrary => "pendrive-no-rekordbox-library",
            Self::OutsideAllowed => "pendrive-path-outside",
            Self::Io(_) => "io",
        }
    }
}

/// Qual formato de biblioteca o pendrive tem (pode ter os dois, como o Rekordbox 7 grava).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Formats {
    /// `PIONEER/rekordbox/export.pdb`
    pub pdb: bool,
    /// `PIONEER/rekordbox/exportLibrary.db`
    pub one_library: bool,
}

/// Pendrive do Rekordbox aberto só para leitura.
#[derive(Debug)]
pub struct RekordboxSource {
    root: PathBuf,
    formats: Formats,
}

/// Abre um pendrive do Rekordbox para **leitura**. Não grava nada, nem cria pasta.
///
/// # Errors
///
/// Veja [`ReadOnlyError`].
pub fn open_readonly(root: &Path) -> Result<RekordboxSource, ReadOnlyError> {
    if !root.is_dir() {
        return Err(ReadOnlyError::NotADirectory);
    }
    let root = root.canonicalize()?;
    let dir = find_child(&root.join(PIONEER), "rekordbox")?;
    let has = |name: &str| find_child(&dir, name).is_ok_and(|p| p.is_file());
    let formats = Formats {
        pdb: has("export.pdb"),
        one_library: has("exportLibrary.db"),
    };
    if !dir.is_dir() || !(formats.pdb || formats.one_library) {
        return Err(ReadOnlyError::NoLibrary);
    }
    Ok(RekordboxSource { root, formats })
}

/// Acha `name` dentro de `dir` sem diferenciar maiúsculas de minúsculas (como no pendrive).
fn find_child(dir: &Path, name: &str) -> Result<PathBuf, ReadOnlyError> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Err(ReadOnlyError::NoLibrary);
    };
    for e in entries {
        let e = e?;
        if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            return Ok(e.path());
        }
    }
    Err(ReadOnlyError::NoLibrary)
}

impl RekordboxSource {
    #[must_use]
    pub fn formats(&self) -> Formats {
        self.formats
    }

    /// Raiz do pendrive (já resolvida).
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Caminho absoluto de um arquivo do pendrive, **só para leitura** por quem precisa de um
    /// caminho (por exemplo, calcular o hash do áudio). Mesmas regras de [`Self::read`].
    ///
    /// # Errors
    ///
    /// [`ReadOnlyError::OutsideAllowed`] se o caminho for absoluto, tiver `..`, não começar por
    /// `PIONEER` ou `Contents`, ou se um vínculo o levar para fora do pendrive; erro de E/S se
    /// o arquivo não existir.
    pub fn resolve(&self, relative: &str) -> Result<PathBuf, ReadOnlyError> {
        let rel = Path::new(relative.trim_start_matches('/'));
        let mut parts = rel.components();
        let first_ok = matches!(
            parts.next(),
            Some(Component::Normal(f))
                if f.to_string_lossy().eq_ignore_ascii_case(PIONEER)
                    || f.to_string_lossy().eq_ignore_ascii_case("Contents")
        );
        if !first_ok || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(ReadOnlyError::OutsideAllowed);
        }
        let full = self.root.join(rel).canonicalize()?;
        if !full.starts_with(&self.root) {
            return Err(ReadOnlyError::OutsideAllowed);
        }
        Ok(full)
    }

    /// Lê um arquivo dado o caminho relativo à raiz (`PIONEER/...` ou `Contents/...`, com `/`).
    ///
    /// # Errors
    ///
    /// Veja [`Self::resolve`].
    pub fn read(&self, relative: &str) -> Result<Vec<u8>, ReadOnlyError> {
        Ok(std::fs::read(self.resolve(relative)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pendrive() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let rb = dir.path().join("PIONEER/rekordbox");
        std::fs::create_dir_all(&rb).unwrap();
        std::fs::write(rb.join("export.pdb"), b"pdb").unwrap();
        std::fs::create_dir_all(dir.path().join("Contents")).unwrap();
        std::fs::write(dir.path().join("Contents/a.mp3"), b"mp3").unwrap();
        std::fs::write(dir.path().join("segredo.txt"), b"x").unwrap();
        dir
    }

    #[test]
    fn opens_and_reads_without_changing_anything() {
        let dir = pendrive();
        let before = std::fs::read_dir(dir.path()).unwrap().count();
        let src = open_readonly(dir.path()).unwrap();
        assert_eq!(
            src.formats(),
            Formats {
                pdb: true,
                one_library: false
            }
        );
        assert_eq!(src.read("PIONEER/rekordbox/export.pdb").unwrap(), b"pdb");
        assert_eq!(src.read("/Contents/a.mp3").unwrap(), b"mp3");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), before);
    }

    #[test]
    fn refuses_pendrive_without_library() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("PIONEER")).unwrap();
        let err = open_readonly(dir.path()).unwrap_err();
        assert_eq!(err.code(), "pendrive-no-rekordbox-library");
    }

    #[test]
    fn refuses_paths_outside_pioneer_and_contents() {
        let dir = pendrive();
        let src = open_readonly(dir.path()).unwrap();
        for bad in [
            "segredo.txt",
            "PIONEER/../segredo.txt",
            "../x",
            "Contents/../segredo.txt",
        ] {
            assert_eq!(
                src.read(bad).unwrap_err().code(),
                "pendrive-path-outside",
                "{bad}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links_that_leave_the_pendrive() {
        let dir = pendrive();
        let fora = tempfile::tempdir().unwrap();
        std::fs::write(fora.path().join("s.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(fora.path().join("s.txt"), dir.path().join("Contents/l.mp3"))
            .unwrap();
        let src = open_readonly(dir.path()).unwrap();
        assert_eq!(
            src.read("Contents/l.mp3").unwrap_err().code(),
            "pendrive-path-outside"
        );
    }
}
