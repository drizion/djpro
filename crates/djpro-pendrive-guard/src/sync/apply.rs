//! "Aplicar no pendrive": grava o plano com backup automático, descarte para `.djpro/trash/` e
//! volta atrás sozinho se algo falhar no meio (spec §14.2.8, itens 4 a 6).
//!
//! Ordem, sempre: abrir (marcador) → conferir que o pendrive não mudou desde o plano → **backup**
//! do que vai ser substituído e do manifesto → mover o que sai para `.djpro/trash/<carimbo>/` →
//! gravar o que entra (temporário em `.djpro/tmp/` e renomear) → novo manifesto. Se qualquer passo
//! falhar, o backup é restaurado antes de devolver o erro. O DJPro **nunca apaga** arquivo do
//! pendrive.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::key::PendriveKey;
use crate::marker::DJPRO_DIR;
use crate::volume::{OpenError, open};

use super::manifest::{self, Manifest};
use super::plan::{ChangeKind, Plan, Source};

const BACKUP_RECORD: &str = "backup.json";
const BACKUP_FILES: &str = "files";
const BACKUP_MANIFEST: &str = "manifest.json";

/// Onde guardar o backup e como identificar esta aplicação.
#[derive(Debug, Clone, Copy)]
pub struct ApplyOptions<'a> {
    /// Carimbo único e ordenável (por exemplo, `2026-12-07T10-30-00`): nome do backup e da
    /// subpasta de `.djpro/trash/`. Só letras, dígitos, `-` e `_`.
    pub stamp: &'a str,
    /// Pasta de backups na pasta de dados do DJPro (nunca no pendrive).
    pub backup_root: &'a Path,
}

/// O que foi feito.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub backup_dir: PathBuf,
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    /// Movidos para `.djpro/trash/<carimbo>/`.
    pub trashed: Vec<String>,
    /// Impressão digital do pendrive depois de aplicar (a nova referência da cópia de trabalho).
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BackupRecord {
    stamp: String,
    added: Vec<String>,
    replaced: Vec<String>,
    trashed: Vec<String>,
    had_manifest: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error("o pendrive mudou desde a prévia")]
    PendriveChanged,
    #[error("carimbo inválido: {0:?}")]
    BadStamp(String),
    #[error("já existe um backup com este carimbo")]
    BackupExists,
    #[error("backup ilegível ou de outro pendrive")]
    BadBackup,
    #[error("falhou e o backup foi restaurado: {0}")]
    RolledBack(String),
    #[error("falhou e a restauração também falhou: {0}")]
    RollbackFailed(String),
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
}

impl ApplyError {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Open(e) => e.code(),
            Self::PendriveChanged => "pendrive-changed",
            Self::BadStamp(_) => "pendrive-bad-stamp",
            Self::BackupExists => "pendrive-backup-exists",
            Self::BadBackup => "pendrive-bad-backup",
            Self::RolledBack(_) => "pendrive-rolled-back",
            Self::RollbackFailed(_) => "pendrive-rollback-failed",
            Self::Io(_) => "io",
        }
    }
}

pub(super) fn check_stamp(stamp: &str) -> Result<(), ApplyError> {
    let ok = !stamp.is_empty()
        && stamp.len() <= 64
        && stamp
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(ApplyError::BadStamp(stamp.to_owned()))
    }
}

fn trash_dir(root: &Path, stamp: &str) -> PathBuf {
    root.join(DJPRO_DIR).join("trash").join(stamp)
}

fn tmp_dir(root: &Path) -> PathBuf {
    root.join(DJPRO_DIR).join("tmp")
}

/// Cria as pastas de `path` e grava `bytes` via temporário (renomear no fim).
fn move_into_place(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(tmp, dest)
}

/// Move `from` para `to`, criando as pastas; não sobrescreve nada em `to`.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut target = to.to_path_buf();
    let mut n = 2;
    while std::fs::symlink_metadata(&target).is_ok() {
        let name = to
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        target = to.with_file_name(format!("{name}.{n}"));
        n += 1;
    }
    std::fs::rename(from, target)
}

fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(from, to).map(|_| ())
}

/// Aplica o plano.
///
/// # Errors
///
/// Veja [`ApplyError`]. Se falhar depois de começar a gravar, o backup é restaurado e o erro é
/// [`ApplyError::RolledBack`].
pub fn apply(
    root: &Path,
    key: &PendriveKey,
    plan: &Plan,
    options: &ApplyOptions<'_>,
) -> Result<Applied, ApplyError> {
    let marker = open(root, key)?;
    check_stamp(options.stamp)?;
    if manifest::fingerprint(root)? != plan.fingerprint {
        return Err(ApplyError::PendriveChanged);
    }
    let backup_dir = options.backup_root.join(&marker.id).join(options.stamp);
    if backup_dir.exists() {
        return Err(ApplyError::BackupExists);
    }

    let record = BackupRecord {
        stamp: options.stamp.to_owned(),
        added: paths(plan, ChangeKind::Add),
        replaced: paths(plan, ChangeKind::Replace),
        trashed: plan.trash.clone(),
        had_manifest: manifest::manifest_path(root).is_file(),
    };
    write_backup(root, &backup_dir, &record)?;

    if let Err(error) = run(root, plan, options.stamp) {
        return match restore_from(root, &backup_dir, &record) {
            Ok(_) => Err(ApplyError::RolledBack(error.to_string())),
            Err(restore_error) => Err(ApplyError::RollbackFailed(format!(
                "{error}; {restore_error}"
            ))),
        };
    }
    Ok(Applied {
        backup_dir,
        added: record.added,
        replaced: record.replaced,
        trashed: record.trashed,
        fingerprint: manifest::fingerprint(root)?,
    })
}

fn paths(plan: &Plan, kind: ChangeKind) -> Vec<String> {
    plan.changes
        .iter()
        .filter(|c| c.kind == kind)
        .map(|c| c.path.clone())
        .collect()
}

/// Guarda o que vai ser substituído e o manifesto antes de tocar no pendrive.
fn write_backup(root: &Path, backup_dir: &Path, record: &BackupRecord) -> std::io::Result<()> {
    let files = backup_dir.join(BACKUP_FILES);
    std::fs::create_dir_all(&files)?;
    for path in &record.replaced {
        copy_file(&root.join(path), &files.join(path))?;
    }
    if record.had_manifest {
        std::fs::copy(
            manifest::manifest_path(root),
            backup_dir.join(BACKUP_MANIFEST),
        )?;
    }
    let json = serde_json::to_vec_pretty(record)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(backup_dir.join(BACKUP_RECORD), json)
}

fn run(root: &Path, plan: &Plan, stamp: &str) -> std::io::Result<()> {
    let trash = trash_dir(root, stamp);
    for path in &plan.trash {
        move_file(&root.join(path), &trash.join(path))?;
    }
    let tmp = tmp_dir(root);
    std::fs::create_dir_all(&tmp)?;
    for (index, change) in plan.changes.iter().enumerate() {
        let staged = tmp.join(index.to_string());
        match &change.source {
            Source::Bytes(bytes) => std::fs::write(&staged, bytes)?,
            Source::File(from) => {
                std::fs::copy(from, &staged)?;
            }
        }
        move_into_place(&staged, &root.join(&change.path))?;
    }
    manifest::save(
        root,
        &Manifest {
            files: plan.desired_sizes.clone(),
        },
    )?;
    // Só o que este passo criou.
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

/// Desfaz uma aplicação a partir do backup dela: devolve o que foi substituído, traz de volta o
/// que foi para `.djpro/trash/`, tira o que foi adicionado (também para a lixeira, com o sufixo
/// `-undo`) e restaura o manifesto.
///
/// # Errors
///
/// `BadBackup` se a pasta não for um backup deste pendrive; erros de E/S.
pub fn restore(root: &Path, key: &PendriveKey, backup_dir: &Path) -> Result<String, ApplyError> {
    let marker = open(root, key)?;
    let from_this_pendrive = backup_dir
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name.to_string_lossy() == marker.id);
    if !from_this_pendrive {
        return Err(ApplyError::BadBackup);
    }
    let text = std::fs::read(backup_dir.join(BACKUP_RECORD)).map_err(|_| ApplyError::BadBackup)?;
    let record: BackupRecord = serde_json::from_slice(&text).map_err(|_| ApplyError::BadBackup)?;
    check_stamp(&record.stamp)?;
    Ok(restore_from(root, backup_dir, &record)?)
}

fn restore_from(root: &Path, backup_dir: &Path, record: &BackupRecord) -> std::io::Result<String> {
    let undo = trash_dir(root, &format!("{}-undo", record.stamp));
    for path in &record.added {
        let current = root.join(path);
        if std::fs::symlink_metadata(&current).is_ok() {
            move_file(&current, &undo.join(path))?;
        }
    }
    let files = backup_dir.join(BACKUP_FILES);
    for path in &record.replaced {
        let staged = tmp_dir(root).join("restore");
        copy_file(&files.join(path), &staged)?;
        let dest = root.join(path);
        // O arquivo de agora vai para a lixeira em vez de ser sobrescrito às cegas.
        if std::fs::symlink_metadata(&dest).is_ok() {
            move_file(&dest, &undo.join(path))?;
        }
        move_into_place(&staged, &dest)?;
    }
    let trash = trash_dir(root, &record.stamp);
    for path in &record.trashed {
        let moved = trash.join(path);
        let dest = root.join(path);
        if moved.is_file() && std::fs::symlink_metadata(&dest).is_err() {
            move_file(&moved, &dest)?;
        }
    }
    if record.had_manifest {
        std::fs::copy(
            backup_dir.join(BACKUP_MANIFEST),
            manifest::manifest_path(root),
        )?;
    } else {
        // O pendrive ainda não tinha manifesto: o que existe agora é do DJPro desta aplicação.
        let _ = std::fs::remove_file(manifest::manifest_path(root));
    }
    let _ = std::fs::remove_dir_all(tmp_dir(root));
    manifest::fingerprint(root)
}

#[cfg(test)]
mod tests {
    use super::super::plan::{Desired, DesiredCopy, DesiredFile, plan};
    use super::super::testutil::{key, prepared};
    use super::*;
    use crate::filesystem::FileSystem;

    fn desired(files: &[(&str, &[u8])]) -> Desired {
        Desired {
            files: files
                .iter()
                .map(|(path, bytes)| DesiredFile {
                    path: (*path).to_owned(),
                    bytes: bytes.to_vec(),
                })
                .collect(),
            copies: Vec::new(),
        }
    }

    fn make_plan(root: &Path, desired: &Desired) -> Plan {
        plan(root, &key(), &FileSystem::ExFat, desired, None).unwrap()
    }

    fn options<'a>(stamp: &'a str, backups: &'a Path) -> ApplyOptions<'a> {
        ApplyOptions {
            stamp,
            backup_root: backups,
        }
    }

    fn root_names(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn first_apply_writes_everything_and_creates_nothing_else_in_the_root() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("a.mp3"), b"audio").unwrap();
        let wanted = Desired {
            files: desired(&[("PIONEER/rekordbox/export.pdb", b"db")]).files,
            copies: vec![DesiredCopy {
                from: src.path().join("a.mp3"),
                to: "Contents/A/a.mp3".into(),
            }],
        };
        let plan = make_plan(pen.path(), &wanted);
        let applied = apply(pen.path(), &key(), &plan, &options("s1", backups.path())).unwrap();

        assert_eq!(applied.added.len(), 2);
        assert_eq!(
            std::fs::read(pen.path().join("PIONEER/rekordbox/export.pdb")).unwrap(),
            b"db"
        );
        assert_eq!(
            std::fs::read(pen.path().join("Contents/A/a.mp3")).unwrap(),
            b"audio"
        );
        assert_eq!(root_names(pen.path()), [".djpro", "Contents", "PIONEER"]);
        assert!(!pen.path().join(".djpro/tmp").exists());
        assert!(applied.backup_dir.join("backup.json").is_file());

        let manifest = manifest::load(pen.path()).unwrap();
        assert_eq!(manifest.files.len(), 2);
        assert_eq!(manifest.files["Contents/A/a.mp3"], 5);
        // Aplicar de novo o mesmo desejado não tem o que fazer.
        assert!(make_plan(pen.path(), &wanted).is_empty());
    }

    #[test]
    fn second_apply_replaces_with_backup_and_moves_removed_files_to_trash() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let first = make_plan(
            pen.path(),
            &desired(&[
                ("PIONEER/rekordbox/export.pdb", b"v1"),
                ("Contents/A/velha.mp3", b"velha"),
                ("Contents/A/fica.mp3", b"fica"),
            ]),
        );
        apply(pen.path(), &key(), &first, &options("s1", backups.path())).unwrap();

        // Arquivo do DJ no meio das pastas do DJPro: nunca é tocado.
        std::fs::write(pen.path().join("Contents/A/meu.mp3"), b"do DJ").unwrap();
        let second = make_plan(
            pen.path(),
            &desired(&[
                ("PIONEER/rekordbox/export.pdb", b"v2-maior"),
                ("Contents/A/fica.mp3", b"fica"),
                ("Contents/A/nova.mp3", b"nova"),
            ]),
        );
        assert_eq!(second.trash, ["Contents/A/velha.mp3"]);
        let applied = apply(pen.path(), &key(), &second, &options("s2", backups.path())).unwrap();

        assert_eq!(applied.replaced, ["PIONEER/rekordbox/export.pdb"]);
        assert_eq!(applied.added, ["Contents/A/nova.mp3"]);
        assert_eq!(applied.trashed, ["Contents/A/velha.mp3"]);
        assert_eq!(
            std::fs::read(pen.path().join("PIONEER/rekordbox/export.pdb")).unwrap(),
            b"v2-maior"
        );
        // Nada foi apagado: o descartado está na lixeira com o conteúdo original.
        assert!(!pen.path().join("Contents/A/velha.mp3").exists());
        assert_eq!(
            std::fs::read(pen.path().join(".djpro/trash/s2/Contents/A/velha.mp3")).unwrap(),
            b"velha"
        );
        // O backup guarda a versão antiga do que foi substituído.
        assert_eq!(
            std::fs::read(
                applied
                    .backup_dir
                    .join("files/PIONEER/rekordbox/export.pdb")
            )
            .unwrap(),
            b"v1"
        );
        assert_eq!(
            std::fs::read(pen.path().join("Contents/A/meu.mp3")).unwrap(),
            b"do DJ"
        );
    }

    #[test]
    fn restore_returns_the_pendrive_to_the_state_before() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let first = make_plan(
            pen.path(),
            &desired(&[
                ("PIONEER/rekordbox/export.pdb", b"v1"),
                ("Contents/A/velha.mp3", b"velha"),
            ]),
        );
        let applied_first =
            apply(pen.path(), &key(), &first, &options("s1", backups.path())).unwrap();
        let manifest_before = manifest::load(pen.path()).unwrap();

        let second = make_plan(
            pen.path(),
            &desired(&[
                ("PIONEER/rekordbox/export.pdb", b"v2-maior"),
                ("Contents/A/nova.mp3", b"nova"),
            ]),
        );
        let applied = apply(pen.path(), &key(), &second, &options("s2", backups.path())).unwrap();

        let fingerprint = restore(pen.path(), &key(), &applied.backup_dir).unwrap();
        assert_eq!(fingerprint, applied_first.fingerprint);
        assert_eq!(
            std::fs::read(pen.path().join("PIONEER/rekordbox/export.pdb")).unwrap(),
            b"v1"
        );
        assert_eq!(
            std::fs::read(pen.path().join("Contents/A/velha.mp3")).unwrap(),
            b"velha"
        );
        assert_eq!(manifest::load(pen.path()).unwrap(), manifest_before);
        // O que tinha sido adicionado e a versão desfeita foram para a lixeira, não apagados.
        assert!(!pen.path().join("Contents/A/nova.mp3").exists());
        assert_eq!(
            std::fs::read(pen.path().join(".djpro/trash/s2-undo/Contents/A/nova.mp3")).unwrap(),
            b"nova"
        );
        assert_eq!(
            std::fs::read(
                pen.path()
                    .join(".djpro/trash/s2-undo/PIONEER/rekordbox/export.pdb")
            )
            .unwrap(),
            b"v2-maior"
        );
    }

    #[test]
    fn apply_refuses_when_the_pendrive_changed_after_the_preview() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let plan = make_plan(pen.path(), &desired(&[("Contents/A/a.mp3", b"a")]));
        std::fs::create_dir_all(pen.path().join("PIONEER/rekordbox")).unwrap();
        std::fs::write(pen.path().join("PIONEER/rekordbox/export.pdb"), b"r").unwrap();
        let err = apply(pen.path(), &key(), &plan, &options("s1", backups.path())).unwrap_err();
        assert_eq!(err.code(), "pendrive-changed");
        assert!(!pen.path().join("Contents").exists());
        assert!(
            !backups.path().exists() || std::fs::read_dir(backups.path()).unwrap().next().is_none()
        );
    }

    #[test]
    fn a_failure_in_the_middle_rolls_everything_back() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let first = make_plan(
            pen.path(),
            &desired(&[("Contents/A/antiga.mp3", b"antiga")]),
        );
        let applied_first =
            apply(pen.path(), &key(), &first, &options("s1", backups.path())).unwrap();

        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("b.mp3"), b"b").unwrap();
        let wanted = Desired {
            files: desired(&[("PIONEER/rekordbox/export.pdb", b"novo")]).files,
            copies: vec![DesiredCopy {
                from: src.path().join("b.mp3"),
                to: "Contents/A/b.mp3".into(),
            }],
        };
        let plan = make_plan(pen.path(), &wanted);
        // A origem some depois da prévia: o 2º passo falha com o 1º já gravado e a antiga descartada.
        std::fs::remove_file(src.path().join("b.mp3")).unwrap();
        let err = apply(pen.path(), &key(), &plan, &options("s2", backups.path())).unwrap_err();
        assert_eq!(err.code(), "pendrive-rolled-back");

        assert!(!pen.path().join("PIONEER/rekordbox/export.pdb").exists());
        assert_eq!(
            std::fs::read(pen.path().join("Contents/A/antiga.mp3")).unwrap(),
            b"antiga"
        );
        assert_eq!(
            manifest::fingerprint(pen.path()).unwrap(),
            applied_first.fingerprint
        );
    }

    #[test]
    fn stamps_and_backups_are_validated() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let plan = make_plan(pen.path(), &desired(&[("Contents/A/a.mp3", b"a")]));
        for stamp in ["", "../fora", "a/b", "com espaço"] {
            let err =
                apply(pen.path(), &key(), &plan, &options(stamp, backups.path())).unwrap_err();
            assert_eq!(err.code(), "pendrive-bad-stamp", "{stamp:?}");
        }
        let applied = apply(pen.path(), &key(), &plan, &options("s1", backups.path())).unwrap();
        let again = make_plan(pen.path(), &desired(&[("Contents/A/b.mp3", b"b")]));
        let err = apply(pen.path(), &key(), &again, &options("s1", backups.path())).unwrap_err();
        assert_eq!(err.code(), "pendrive-backup-exists");

        // Um backup de outro pendrive não restaura neste.
        let other = prepared();
        let err = restore(other.path(), &key(), &applied.backup_dir).unwrap_err();
        assert_eq!(err.code(), "pendrive-bad-backup");
    }

    #[test]
    fn apply_needs_a_prepared_pendrive() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let plan = make_plan(pen.path(), &desired(&[("Contents/A/a.mp3", b"a")]));
        let wrong = crate::key::PendriveKey::from_bytes([9; crate::key::KEY_LEN]);
        let err = apply(pen.path(), &wrong, &plan, &options("s1", backups.path())).unwrap_err();
        assert_eq!(err.code(), "pendrive-marker-signature");
        assert!(!pen.path().join("Contents").exists());
    }
}
