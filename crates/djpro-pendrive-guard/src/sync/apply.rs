//! "Aplicar no pendrive": grava o plano com backup automático, descarte para `.djpro/trash/` e
//! volta atrás sozinho se algo falhar no meio (spec §14.2.8, itens 4 a 6).
//!
//! Ordem, sempre: abrir (marcador) → conferir que o pendrive não mudou desde o plano → **backup**
//! do que vai ser substituído e do manifesto → mover o que sai para `.djpro/trash/<carimbo>/` →
//! gravar o que entra (temporário em `.djpro/tmp/` e renomear) → novo manifesto. Se qualquer passo
//! falhar, o backup é restaurado antes de devolver o erro. O DJPro **nunca apaga** arquivo do
//! pendrive.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::durable;
use crate::key::PendriveKey;
use crate::marker::DJPRO_DIR;
use crate::volume::{OpenError, open};

use super::manifest::{self, Manifest};
use super::plan::{Change, ChangeKind, Plan, Source};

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

/// Etapa da aplicação, na ordem em que acontecem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Backup do que vai ser substituído.
    Backup,
    /// O que sai vai para `.djpro/trash/`.
    Trash,
    /// Cópia dos áudios (`Contents/`).
    Audio,
    /// Análises de cada faixa (`PIONEER/USBANLZ/`: grade, ondas e cues).
    Analysis,
    /// Biblioteca (`export.pdb` e `exportLibrary.db`).
    Library,
    /// Descarga das pastas e dos nomes para o dispositivo (`fsync`), antes de conferir.
    Flush,
    /// Conferência do que foi gravado.
    Verify,
}

impl Phase {
    /// Código estável para a UI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Backup => "backup",
            Self::Trash => "trash",
            Self::Audio => "audio",
            Self::Analysis => "analysis",
            Self::Library => "library",
            Self::Flush => "flush",
            Self::Verify => "verify",
        }
    }
}

/// Andamento de uma etapa: `done` de `total` itens e os bytes correspondentes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub done: usize,
    pub total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// Etapa de gravação a que o caminho pertence.
fn write_phase(path: &str) -> Phase {
    if path.starts_with("Contents/") {
        Phase::Audio
    } else if path.starts_with("PIONEER/USBANLZ/") {
        Phase::Analysis
    } else {
        Phase::Library
    }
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

fn tmp_dir_parent(root: &Path) -> PathBuf {
    root.join(DJPRO_DIR)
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

/// Anota em `dirs` a pasta de `dest` e as de cima, até a raiz do pendrive: todas precisam ser
/// descarregadas para os nomes novos estarem no dispositivo.
fn note_dirs(root: &Path, dest: &Path, dirs: &mut BTreeSet<PathBuf>) {
    for dir in dest.ancestors().skip(1) {
        if !dir.starts_with(root) {
            break;
        }
        dirs.insert(dir.to_path_buf());
    }
}

/// Descarrega as pastas anotadas, as mais fundas primeiro.
fn flush_dirs(dirs: &BTreeSet<PathBuf>, mut on_flushed: impl FnMut(usize)) -> std::io::Result<()> {
    for (n, dir) in dirs.iter().rev().enumerate() {
        durable::sync_dir(dir)?;
        on_flushed(n + 1);
    }
    Ok(())
}

/// Move `from` para `to`, criando as pastas; não sobrescreve nada em `to`.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let from_dir = from.parent().map(Path::to_path_buf);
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
    std::fs::rename(from, &target)?;
    // Os dois nomes (o que saiu e o que entrou) precisam estar no dispositivo.
    for dir in [from_dir.as_deref(), target.parent()].into_iter().flatten() {
        durable::sync_dir(dir)?;
    }
    Ok(())
}

/// Cópia durável (arquivo descarregado), usada no que volta para o pendrive.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    durable::copy_file(from, to)
}

/// Cópia comum, para o backup (fica no PC, não no pendrive).
fn copy_backup_file(from: &Path, to: &Path) -> std::io::Result<()> {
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
    apply_with_progress(root, key, plan, options, &mut |_| {})
}

/// Como [`apply`], avisando o andamento de cada etapa em `on_progress` (no começo de cada etapa e
/// a cada item concluído). Os áudios são gravados primeiro, depois as análises e, por último, a
/// biblioteca: se algo falhar no meio, o banco nunca aponta para o que não chegou.
///
/// # Errors
///
/// Os mesmos de [`apply`]. Depois de gravar, cada arquivo é conferido pelo tamanho; se algum não
/// bater, o backup é restaurado.
pub fn apply_with_progress(
    root: &Path,
    key: &PendriveKey,
    plan: &Plan,
    options: &ApplyOptions<'_>,
    on_progress: &mut dyn FnMut(Progress),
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
    write_backup(root, &backup_dir, &record, on_progress)?;

    if let Err(error) = run(root, plan, options.stamp, on_progress) {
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
fn write_backup(
    root: &Path,
    backup_dir: &Path,
    record: &BackupRecord,
    on_progress: &mut dyn FnMut(Progress),
) -> std::io::Result<()> {
    let files = backup_dir.join(BACKUP_FILES);
    std::fs::create_dir_all(&files)?;
    let total = record.replaced.len();
    let (mut bytes_done, mut bytes_total) = (0, 0);
    for path in &record.replaced {
        bytes_total += std::fs::metadata(root.join(path)).map_or(0, |m| m.len());
    }
    let mut report = |done: usize, bytes_done: u64| {
        on_progress(Progress {
            phase: Phase::Backup,
            done,
            total,
            bytes_done,
            bytes_total,
        });
    };
    report(0, 0);
    for (n, path) in record.replaced.iter().enumerate() {
        copy_backup_file(&root.join(path), &files.join(path))?;
        bytes_done += std::fs::metadata(files.join(path)).map_or(0, |m| m.len());
        report(n + 1, bytes_done);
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

fn run(
    root: &Path,
    plan: &Plan,
    stamp: &str,
    on_progress: &mut dyn FnMut(Progress),
) -> std::io::Result<()> {
    let trash = trash_dir(root, stamp);
    let trash_total = plan.trash.len();
    // Pastas que ganharam nomes novos e ainda precisam ser descarregadas.
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    dirs.insert(tmp_dir(root));
    dirs.insert(tmp_dir_parent(root));
    on_progress(Progress {
        phase: Phase::Trash,
        done: 0,
        total: trash_total,
        bytes_done: 0,
        bytes_total: 0,
    });
    for (n, path) in plan.trash.iter().enumerate() {
        move_file(&root.join(path), &trash.join(path))?;
        note_dirs(root, &trash.join(path), &mut dirs);
        on_progress(Progress {
            phase: Phase::Trash,
            done: n + 1,
            total: trash_total,
            bytes_done: 0,
            bytes_total: 0,
        });
    }
    let tmp = tmp_dir(root);
    std::fs::create_dir_all(&tmp)?;
    // Áudios, depois análises, por último a biblioteca (o índice só aparece com tudo no lugar).
    for phase in [Phase::Audio, Phase::Analysis, Phase::Library] {
        let step: Vec<(usize, &Change)> = plan
            .changes
            .iter()
            .enumerate()
            .filter(|(_, c)| write_phase(&c.path) == phase)
            .collect();
        let bytes_total: u64 = step.iter().map(|(_, c)| c.size).sum();
        let mut bytes_done = 0;
        let mut report = |done: usize, bytes_done: u64| {
            on_progress(Progress {
                phase,
                done,
                total: step.len(),
                bytes_done,
                bytes_total,
            });
        };
        report(0, 0);
        for (n, (index, change)) in step.iter().enumerate() {
            let staged = tmp.join(index.to_string());
            // O arquivo é descarregado inteiro **antes** de ganhar o nome definitivo.
            match &change.source {
                Source::Bytes(bytes) => durable::write_file(&staged, bytes)?,
                Source::File(from) => durable::copy_file(from, &staged)?,
            }
            let dest = root.join(&change.path);
            move_into_place(&staged, &dest)?;
            note_dirs(root, &dest, &mut dirs);
            bytes_done += change.size;
            report(n + 1, bytes_done);
        }
    }
    // Descarga das pastas: os nomes novos só valem depois de estarem no dispositivo.
    let flush_total = dirs.len();
    let flush = |done: usize| Progress {
        phase: Phase::Flush,
        done,
        total: flush_total,
        bytes_done: 0,
        bytes_total: 0,
    };
    on_progress(flush(0));
    flush_dirs(&dirs, |done| on_progress(flush(done)))?;
    verify_written(root, plan, on_progress)?;
    manifest::save(
        root,
        &Manifest {
            files: plan.desired_sizes.clone(),
        },
    )?;
    // Só o que este passo criou.
    let _ = std::fs::remove_dir_all(&tmp);
    durable::sync_dir(&tmp_dir_parent(root))?;
    Ok(())
}

/// Conferência: tudo que entrou está no pendrive com o tamanho esperado.
fn verify_written(
    root: &Path,
    plan: &Plan,
    on_progress: &mut dyn FnMut(Progress),
) -> std::io::Result<()> {
    on_progress(Progress {
        phase: Phase::Verify,
        done: 0,
        total: plan.changes.len(),
        bytes_done: 0,
        bytes_total: plan.bytes_to_write,
    });
    let mut bytes_checked = 0;
    for (n, change) in plan.changes.iter().enumerate() {
        let on_disk = std::fs::metadata(root.join(&change.path))?.len();
        if on_disk != change.size {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("a gravação não confere: {}", change.path),
            ));
        }
        bytes_checked += change.size;
        on_progress(Progress {
            phase: Phase::Verify,
            done: n + 1,
            total: plan.changes.len(),
            bytes_done: bytes_checked,
            bytes_total: plan.bytes_to_write,
        });
    }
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
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    dirs.insert(tmp_dir_parent(root));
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
        note_dirs(root, &dest, &mut dirs);
    }
    let trash = trash_dir(root, &record.stamp);
    for path in &record.trashed {
        let moved = trash.join(path);
        let dest = root.join(path);
        if moved.is_file() && std::fs::symlink_metadata(&dest).is_err() {
            move_file(&moved, &dest)?;
            note_dirs(root, &dest, &mut dirs);
        }
    }
    if record.had_manifest {
        copy_file(
            &backup_dir.join(BACKUP_MANIFEST),
            &manifest::manifest_path(root),
        )?;
    } else {
        // O pendrive ainda não tinha manifesto: o que existe agora é do DJPro desta aplicação.
        let _ = std::fs::remove_file(manifest::manifest_path(root));
    }
    let _ = std::fs::remove_dir_all(tmp_dir(root));
    flush_dirs(&dirs, |_| {})?;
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
    fn applying_over_a_library_rewritten_by_rekordbox_keeps_it_in_the_backup() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let first = make_plan(
            pen.path(),
            &desired(&[("PIONEER/rekordbox/export.pdb", b"djpro")]),
        );
        apply(pen.path(), &key(), &first, &options("s1", backups.path())).unwrap();
        // O Rekordbox regrava o banco ao tocar o pendrive.
        std::fs::write(
            pen.path().join("PIONEER/rekordbox/export.pdb"),
            b"do rekordbox",
        )
        .unwrap();

        let second = plan(
            pen.path(),
            &key(),
            &FileSystem::ExFat,
            &desired(&[("PIONEER/rekordbox/export.pdb", b"djpro-2")]),
            Some(first.fingerprint()),
        )
        .unwrap();
        assert!(second.external_changes());
        let applied = apply(pen.path(), &key(), &second, &options("s2", backups.path())).unwrap();
        assert_eq!(
            std::fs::read(pen.path().join("PIONEER/rekordbox/export.pdb")).unwrap(),
            b"djpro-2"
        );
        assert_eq!(
            std::fs::read(
                applied
                    .backup_dir
                    .join("files/PIONEER/rekordbox/export.pdb")
            )
            .unwrap(),
            b"do rekordbox"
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

    fn progress_of(
        pen: &Path,
        backups: &Path,
        plan: &Plan,
        stamp: &str,
    ) -> (Result<Applied, ApplyError>, Vec<Progress>) {
        let mut seen = Vec::new();
        let result = apply_with_progress(pen, &key(), plan, &options(stamp, backups), &mut |p| {
            seen.push(p);
        });
        (result, seen)
    }

    #[test]
    fn progress_goes_phase_by_phase_with_the_library_last() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("a.mp3"), b"audio!").unwrap();
        let wanted = Desired {
            files: desired(&[
                ("PIONEER/rekordbox/export.pdb", b"db"),
                ("PIONEER/USBANLZ/P001/00000001/ANLZ0000.DAT", b"dat"),
            ])
            .files,
            copies: vec![DesiredCopy {
                from: src.path().join("a.mp3"),
                to: "Contents/A/a.mp3".into(),
            }],
        };
        let plan = make_plan(pen.path(), &wanted);
        let (result, seen) = progress_of(pen.path(), backups.path(), &plan, "s1");
        result.unwrap();

        // Ordem das etapas, sem repetir.
        let mut order: Vec<Phase> = Vec::new();
        for p in &seen {
            if order.last() != Some(&p.phase) {
                order.push(p.phase);
            }
        }
        assert_eq!(
            order,
            [
                Phase::Backup,
                Phase::Trash,
                Phase::Audio,
                Phase::Analysis,
                Phase::Library,
                Phase::Flush,
                Phase::Verify
            ]
        );
        let last = |phase: Phase| *seen.iter().rev().find(|p| p.phase == phase).unwrap();
        let audio = last(Phase::Audio);
        assert_eq!((audio.done, audio.total, audio.bytes_done), (1, 1, 6));
        assert_eq!(last(Phase::Analysis).total, 1);
        assert_eq!(last(Phase::Library).total, 1);
        let verify = last(Phase::Verify);
        assert_eq!((verify.done, verify.total), (3, 3));
    }

    #[test]
    fn a_write_that_does_not_match_the_plan_is_rolled_back() {
        let pen = prepared();
        let backups = tempfile::tempdir().unwrap();
        let src = tempfile::tempdir().unwrap();
        let file = src.path().join("a.mp3");
        std::fs::write(&file, b"audio").unwrap();
        let wanted = Desired {
            files: Vec::new(),
            copies: vec![DesiredCopy {
                from: file.clone(),
                to: "Contents/A/a.mp3".into(),
            }],
        };
        let plan = make_plan(pen.path(), &wanted);
        // O arquivo de origem muda depois da prévia: o que chega ao pendrive não é o planejado.
        std::fs::write(&file, b"audio bem maior").unwrap();
        let (result, _) = progress_of(pen.path(), backups.path(), &plan, "s1");

        assert_eq!(result.unwrap_err().code(), "pendrive-rolled-back");
        assert!(!pen.path().join("Contents/A/a.mp3").exists());
        assert!(
            manifest::load(pen.path()).is_err()
                || manifest::load(pen.path()).unwrap().files.is_empty()
        );
    }

    #[test]
    fn a_flush_failure_at_any_point_rolls_back_and_leaves_the_pendrive_as_it_was() {
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("a.mp3"), b"audio").unwrap();
        let wanted = Desired {
            files: desired(&[
                ("PIONEER/rekordbox/export.pdb", b"db"),
                ("PIONEER/USBANLZ/P001/00000001/ANLZ0000.DAT", b"dat"),
            ])
            .files,
            copies: vec![DesiredCopy {
                from: src.path().join("a.mp3"),
                to: "Contents/A/a.mp3".into(),
            }],
        };
        let mut failures = 0;
        for n in 1..=40 {
            let pen = prepared();
            let backups = tempfile::tempdir().unwrap();
            let before = manifest::fingerprint(pen.path()).unwrap();
            let plan = make_plan(pen.path(), &wanted);
            durable::fail_flush_at(Some(n));
            let result = apply(pen.path(), &key(), &plan, &options("s1", backups.path()));
            durable::fail_flush_at(None);
            match result {
                Ok(_) => {
                    // Passou do último ponto de descarga: não há mais falhas a simular.
                    assert!(pen.path().join("Contents/A/a.mp3").is_file());
                    break;
                }
                Err(e) => {
                    failures += 1;
                    assert_eq!(e.code(), "pendrive-rolled-back", "falha na descarga {n}");
                    assert_eq!(manifest::fingerprint(pen.path()).unwrap(), before, "{n}");
                    assert!(!pen.path().join("Contents/A/a.mp3").exists(), "{n}");
                    assert!(
                        !pen.path().join("PIONEER/rekordbox/export.pdb").exists(),
                        "{n}"
                    );
                }
            }
        }
        // 3 arquivos descarregados + pastas: há bem mais que 3 pontos de falha.
        assert!(failures >= 6, "só {failures} pontos de descarga");
    }
}
