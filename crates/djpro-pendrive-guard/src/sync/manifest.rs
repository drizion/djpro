//! O que o DJPro gravou no pendrive (`.djpro/manifest.json`) e a impressão digital do estado dele.
//!
//! O manifesto lista **só os arquivos que o DJPro escreveu**. É ele que separa o que o DJPro pode
//! mover para `.djpro/trash/` do que é do DJ: um arquivo fora do manifesto nunca é tocado.
//! A impressão digital serve para saber se o pendrive mudou fora do DJPro (por exemplo, se o DJ o
//! ligou no Rekordbox) desde a última vez que o DJPro olhou (spec §14.2.8, item 4).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::hex;
use crate::marker::DJPRO_DIR;

/// Nome do manifesto dentro de `.djpro/`.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Pastas da raiz que o DJPro gerencia (as que os players exigem).
pub(crate) const MANAGED_ROOTS: [&str; 2] = ["PIONEER", "Contents"];

/// Arquivos gravados pelo DJPro: caminho relativo à raiz (com `/`) e tamanho em bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub files: BTreeMap<String, u64>,
}

#[must_use]
pub fn manifest_path(root: &Path) -> PathBuf {
    root.join(DJPRO_DIR).join(MANIFEST_FILE)
}

/// Lê o manifesto; um pendrive recém-preparado ainda não tem e devolve um vazio.
///
/// # Errors
///
/// Se o arquivo existir mas não puder ser lido ou estiver corrompido.
pub fn load(root: &Path) -> std::io::Result<Manifest> {
    match std::fs::read(manifest_path(root)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Manifest::default()),
        Err(e) => Err(e),
    }
}

/// Grava o manifesto (temporário + renomear).
///
/// # Errors
///
/// Erros de E/S.
pub fn save(root: &Path, manifest: &Manifest) -> std::io::Result<()> {
    let path = manifest_path(root);
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(manifest)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    crate::durable::write_file(&tmp, &json)?;
    std::fs::rename(&tmp, &path)?;
    if let Some(dir) = path.parent() {
        crate::durable::sync_dir(dir)?;
    }
    Ok(())
}

/// Lista (caminho relativo, tamanho) de todos os arquivos sob `dir`, sem seguir vínculos.
pub(crate) fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, u64)>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = format!("{rel}/{name}");
        let meta = std::fs::symlink_metadata(entry.path())?;
        if meta.is_dir() {
            walk(&entry.path(), &rel, out)?;
        } else if meta.is_file() {
            out.push((rel, meta.len()));
        }
    }
    Ok(())
}

/// Impressão digital do estado do pendrive: caminho e tamanho de tudo em `PIONEER` e `Contents`,
/// o **conteúdo** de `PIONEER/rekordbox/` (os bancos) e o manifesto.
///
/// Os arquivos de análise e os áudios entram só por caminho e tamanho, para não ler gigabytes a
/// cada conferência.
///
/// # Errors
///
/// Erros de E/S.
pub fn fingerprint(root: &Path) -> std::io::Result<String> {
    let mut files = Vec::new();
    for top in MANAGED_ROOTS {
        let dir = root.join(top);
        if dir.is_dir() {
            walk(&dir, top, &mut files)?;
        }
    }
    files.sort();
    let mut hasher = Sha256::new();
    for (path, size) in &files {
        hasher.update(path.as_bytes());
        hasher.update([0]);
        hasher.update(size.to_be_bytes());
        if path.starts_with("PIONEER/rekordbox/") {
            hasher.update(std::fs::read(root.join(path))?);
        }
    }
    hasher.update(b"manifest");
    let manifest = serde_json::to_vec(&load(root)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    hasher.update(manifest);
    Ok(hex::encode(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, bytes: &[u8]) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn missing_manifest_is_empty_and_saves_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(DJPRO_DIR)).unwrap();
        assert_eq!(load(dir.path()).unwrap(), Manifest::default());
        let manifest = Manifest {
            files: BTreeMap::from([("Contents/A/x.mp3".to_owned(), 10)]),
        };
        save(dir.path(), &manifest).unwrap();
        assert_eq!(load(dir.path()).unwrap(), manifest);
    }

    #[test]
    fn corrupted_manifest_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".djpro/manifest.json", b"{ quebrado");
        assert!(load(dir.path()).is_err());
    }

    #[test]
    fn fingerprint_changes_with_database_content_and_with_files_but_not_with_other_folders() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(DJPRO_DIR)).unwrap();
        write(dir.path(), "PIONEER/rekordbox/export.pdb", b"aaaa");
        write(dir.path(), "Contents/A/x.mp3", b"12345");
        let base = fingerprint(dir.path()).unwrap();
        assert_eq!(fingerprint(dir.path()).unwrap(), base);

        // Fora de PIONEER e Contents não conta (arquivos do DJ).
        write(dir.path(), "Fotos/a.jpg", b"x");
        assert_eq!(fingerprint(dir.path()).unwrap(), base);

        // Mesmo tamanho, outro conteúdo no banco: muda.
        write(dir.path(), "PIONEER/rekordbox/export.pdb", b"bbbb");
        let changed_db = fingerprint(dir.path()).unwrap();
        assert_ne!(changed_db, base);

        // Arquivo novo em Contents: muda.
        write(dir.path(), "Contents/A/y.mp3", b"1");
        assert_ne!(fingerprint(dir.path()).unwrap(), changed_db);
    }
}
