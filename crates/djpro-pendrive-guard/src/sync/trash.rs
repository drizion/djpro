//! A lixeira do DJPro no pendrive (`.djpro/trash/<carimbo>/...`): listar o que foi descartado e
//! trazer de volta um arquivo (spec §14.2.8, itens 5 e 6).
//!
//! O que o DJPro descarta nunca é apagado: vai para a lixeira, fora de `PIONEER` e `Contents`
//! (os aparelhos e o Rekordbox não a enxergam). Só os **áudios** (`Contents/`) são oferecidos para
//! voltar; os arquivos de `PIONEER/` que aparecem lá são restos internos de um "Desfazer".
//!
//! Um arquivo trazido de volta passa a ser do DJ (não entra no manifesto): o DJPro não o move nem o
//! descarta de novo. Nunca sobrescreve: se o caminho original estiver ocupado, a restauração é
//! recusada.

use std::path::Path;

use crate::key::PendriveKey;
use crate::marker::DJPRO_DIR;
use crate::volume::{OpenError, open};

use super::apply::check_stamp;
use super::manifest;
use super::plan::check_path;

const TRASH_DIR: &str = "trash";

/// Um arquivo na lixeira.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashItem {
    /// Subpasta de `.djpro/trash/` (o carimbo da aplicação que o descartou).
    pub stamp: String,
    /// Onde ele estava no pendrive (relativo à raiz, com `/`): `Contents/...`.
    pub path: String,
    pub size: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum TrashError {
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("item da lixeira inválido: {0:?}")]
    BadItem(String),
    #[error("o item não está mais na lixeira: {0:?}")]
    Missing(String),
    #[error("já existe um arquivo no lugar de origem: {0:?}")]
    Occupied(String),
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
}

impl TrashError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Open(e) => e.code(),
            Self::BadItem(_) => "pendrive-trash-bad-item",
            Self::Missing(_) => "pendrive-trash-missing",
            Self::Occupied(_) => "pendrive-trash-occupied",
            Self::Io(_) => "io",
        }
    }
}

/// Lista os áudios na lixeira, do carimbo mais novo ao mais antigo e, dentro dele, por caminho.
///
/// # Errors
///
/// Se o pendrive não for um Pendrive DJPro aberto por esta chave, ou em erro de leitura.
pub fn list(root: &Path, key: &PendriveKey) -> Result<Vec<TrashItem>, TrashError> {
    open(root, key)?;
    let base = root.join(DJPRO_DIR).join(TRASH_DIR);
    let Ok(stamps) = std::fs::read_dir(&base) else {
        return Ok(Vec::new());
    };
    let mut items = Vec::new();
    for stamp in stamps {
        let stamp = stamp?;
        if !stamp.file_type()?.is_dir() {
            continue;
        }
        let name = stamp.file_name().to_string_lossy().into_owned();
        let mut found = Vec::new();
        manifest::walk(&stamp.path(), "", &mut found)?;
        for (rel, size) in found {
            let path = rel.trim_start_matches('/').to_owned();
            if path.starts_with("Contents/") {
                items.push(TrashItem {
                    stamp: name.clone(),
                    path,
                    size,
                });
            }
        }
    }
    items.sort_by(|a, b| b.stamp.cmp(&a.stamp).then_with(|| a.path.cmp(&b.path)));
    Ok(items)
}

/// Traz de volta um áudio da lixeira, para o caminho de onde saiu.
///
/// # Errors
///
/// [`TrashError::BadItem`] se o carimbo ou o caminho não forem válidos (só `Contents/`),
/// [`TrashError::Missing`] se o item sumiu e [`TrashError::Occupied`] se o lugar de origem já tem
/// um arquivo (nada é sobrescrito).
pub fn restore_item(
    root: &Path,
    key: &PendriveKey,
    stamp: &str,
    path: &str,
) -> Result<(), TrashError> {
    open(root, key)?;
    let bad = || TrashError::BadItem(format!("{stamp}/{path}"));
    check_stamp(stamp).map_err(|_| bad())?;
    check_path(path).map_err(|_| bad())?;
    if !path.starts_with("Contents/") {
        return Err(bad());
    }
    let from = root.join(DJPRO_DIR).join(TRASH_DIR).join(stamp).join(path);
    if !std::fs::symlink_metadata(&from).is_ok_and(|m| m.is_file()) {
        return Err(TrashError::Missing(format!("{stamp}/{path}")));
    }
    let to = root.join(path);
    if occupied(&to)? {
        return Err(TrashError::Occupied(path.to_owned()));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(&from, &to)?;
    remove_empty_parents(&from, &root.join(DJPRO_DIR).join(TRASH_DIR));
    Ok(())
}

/// Já existe algo em `to`? O FAT não diferencia maiúsculas: compara o nome ignorando isso.
fn occupied(to: &Path) -> std::io::Result<bool> {
    if std::fs::symlink_metadata(to).is_ok() {
        return Ok(true);
    }
    let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
        return Ok(false);
    };
    let wanted = name.to_string_lossy().to_lowercase();
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Ok(false);
    };
    for entry in entries {
        if entry?.file_name().to_string_lossy().to_lowercase() == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Remove as pastas vazias que ficaram na lixeira (`remove_dir` só remove pasta vazia; nunca arquivo).
fn remove_empty_parents(moved: &Path, stop: &Path) {
    let mut dir = moved.parent();
    while let Some(d) = dir {
        if d == stop || std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::{key, prepared};
    use super::*;

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn lists_only_audio_newest_stamp_first() {
        let dir = prepared();
        put(
            dir.path(),
            ".djpro/trash/2026-12-05/Contents/A/velha.mp3",
            b"1",
        );
        put(
            dir.path(),
            ".djpro/trash/2026-12-07/Contents/B/outra.mp3",
            b"22",
        );
        put(
            dir.path(),
            ".djpro/trash/2026-12-07/PIONEER/rekordbox/export.pdb",
            b"x",
        );
        let items = list(dir.path(), &key()).unwrap();
        assert_eq!(
            items,
            [
                TrashItem {
                    stamp: "2026-12-07".into(),
                    path: "Contents/B/outra.mp3".into(),
                    size: 2
                },
                TrashItem {
                    stamp: "2026-12-05".into(),
                    path: "Contents/A/velha.mp3".into(),
                    size: 1
                },
            ]
        );
    }

    #[test]
    fn empty_when_there_is_no_trash() {
        let dir = prepared();
        assert_eq!(list(dir.path(), &key()).unwrap().len(), 0);
    }

    #[test]
    fn restore_moves_the_file_back_and_tidies_the_trash() {
        let dir = prepared();
        put(
            dir.path(),
            ".djpro/trash/s1/Contents/A/velha.mp3",
            b"musica",
        );
        restore_item(dir.path(), &key(), "s1", "Contents/A/velha.mp3").unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("Contents/A/velha.mp3")).unwrap(),
            b"musica"
        );
        assert!(!dir.path().join(".djpro/trash/s1").exists());
        assert!(dir.path().join(".djpro/trash").exists());
    }

    #[test]
    fn restore_never_overwrites_even_with_another_case() {
        let dir = prepared();
        put(
            dir.path(),
            ".djpro/trash/s1/Contents/A/velha.mp3",
            b"da lixeira",
        );
        put(dir.path(), "Contents/A/VELHA.mp3", b"do dj");
        let err = restore_item(dir.path(), &key(), "s1", "Contents/A/velha.mp3").unwrap_err();
        assert_eq!(err.code(), "pendrive-trash-occupied");
        assert_eq!(
            std::fs::read(dir.path().join("Contents/A/VELHA.mp3")).unwrap(),
            b"do dj"
        );
        assert!(
            dir.path()
                .join(".djpro/trash/s1/Contents/A/velha.mp3")
                .is_file()
        );
    }

    #[test]
    fn restore_refuses_unsafe_or_missing_items() {
        let dir = prepared();
        put(dir.path(), ".djpro/trash/s1/PIONEER/x.pdb", b"x");
        for (stamp, path) in [
            ("s1", "PIONEER/x.pdb"),
            ("s1", "Contents/../x"),
            ("../s1", "Contents/a.mp3"),
            ("", "Contents/a.mp3"),
        ] {
            let err = restore_item(dir.path(), &key(), stamp, path).unwrap_err();
            assert_eq!(err.code(), "pendrive-trash-bad-item", "{stamp}/{path}");
        }
        let err = restore_item(dir.path(), &key(), "s1", "Contents/a.mp3").unwrap_err();
        assert_eq!(err.code(), "pendrive-trash-missing");
    }
}
