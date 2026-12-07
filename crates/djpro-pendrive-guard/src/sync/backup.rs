//! Backups do DJPro: ficam na pasta de dados, separados por pendrive, e guardam-se os **10 mais
//! recentes**. Os mais antigos só saem depois de o DJPro avisar e o DJ confirmar: este módulo só
//! **lista** os excedentes e apaga o que a chamada, já confirmada pelo DJ, mandar.

use std::path::{Path, PathBuf};

/// Quantos backups se guardam por pendrive.
pub const KEEP_BACKUPS: usize = 10;

/// Um backup guardado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInfo {
    pub dir: PathBuf,
    /// O carimbo (nome da pasta); ordena do mais antigo ao mais novo.
    pub stamp: String,
}

/// Backups de um pendrive, do mais antigo ao mais novo.
///
/// # Errors
///
/// Erros de E/S (a falta da pasta devolve lista vazia).
pub fn list(backup_root: &Path, pendrive_id: &str) -> std::io::Result<Vec<BackupInfo>> {
    let dir = backup_root.join(pendrive_id);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.push(BackupInfo {
                stamp: entry.file_name().to_string_lossy().into_owned(),
                dir: entry.path(),
            });
        }
    }
    found.sort_by(|a, b| a.stamp.cmp(&b.stamp));
    Ok(found)
}

/// Os backups além dos `keep` mais recentes: o DJ precisa confirmar antes de apagá-los.
#[must_use]
pub fn excess(all: &[BackupInfo], keep: usize) -> Vec<BackupInfo> {
    all.len()
        .checked_sub(keep)
        .map(|n| all[..n].to_vec())
        .unwrap_or_default()
}

/// Apaga um backup. **Só chamar depois de o DJ confirmar.**
///
/// # Errors
///
/// Erros de E/S.
pub fn delete(info: &BackupInfo) -> std::io::Result<()> {
    std::fs::remove_dir_all(&info.dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_oldest_first_and_reports_only_the_excess() {
        let root = tempfile::tempdir().unwrap();
        for day in 1..=12 {
            std::fs::create_dir_all(root.path().join(format!("pen/2026-12-{day:02}T10-00-00")))
                .unwrap();
        }
        std::fs::write(root.path().join("pen/solto.txt"), b"x").unwrap();
        let all = list(root.path(), "pen").unwrap();
        assert_eq!(all.len(), 12);
        assert_eq!(all[0].stamp, "2026-12-01T10-00-00");
        let excess = excess(&all, KEEP_BACKUPS);
        assert_eq!(
            excess.iter().map(|b| b.stamp.as_str()).collect::<Vec<_>>(),
            ["2026-12-01T10-00-00", "2026-12-02T10-00-00"]
        );
        assert_eq!(super::excess(&all[..10], KEEP_BACKUPS), vec![]);
        // Nada é apagado até alguém chamar `delete`.
        assert_eq!(list(root.path(), "pen").unwrap().len(), 12);
        delete(&excess[0]).unwrap();
        assert_eq!(list(root.path(), "pen").unwrap().len(), 11);
    }

    #[test]
    fn unknown_pendrive_has_no_backups() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(list(root.path(), "nenhum").unwrap(), vec![]);
    }
}
