//! Auxiliares dos testes de sincronização.

use crate::filesystem::FileSystem;
use crate::key::{KEY_LEN, PendriveKey};
use crate::volume::prepare;

pub(crate) fn key() -> PendriveKey {
    PendriveKey::from_bytes([3; KEY_LEN])
}

/// Um pendrive recém-preparado, em pasta temporária.
pub(crate) fn prepared() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    prepare(
        dir.path(),
        &FileSystem::ExFat,
        &key(),
        "0.1.6",
        "2026-12-07",
    )
    .unwrap();
    dir
}
