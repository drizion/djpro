//! Pendrive DJPro (spec §14.2.8, experimental): recursos experimentais, chave, escolha e preparo.
//!
//! Esta camada só liga a guarda (`djpro-pendrive-guard`) à UI:
//! - os recursos experimentais ficam em `experimental.json`, na pasta de configuração do app, e
//!   **nascem desligados**; todo comando do pendrive recusa com `experimental-off` enquanto o
//!   recurso não for ligado (a UI esconde as telas, mas a regra vale no backend);
//! - a chave que assina o marcador de cada pendrive fica em `pendrive.key`, na mesma pasta;
//! - listar pendrives **só lê**; o único comando que grava é `pendrive_prepare`, e só em
//!   pendrives novos (a guarda confere sistema de arquivos e vestígios do Rekordbox).

#![allow(clippy::needless_pass_by_value)]

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use djpro_pendrive_guard::{
    FileSystem, KeyError, PendriveKey, key, open, partition, prepare, traces, volume,
};
use serde::{Deserialize, Serialize};
use sysinfo::Disks;
use tauri::{AppHandle, Manager};

use crate::{error::IpcError, pendrive_known as pd_known, usb_disk};

/// Recursos experimentais que existem. `pendrive` e `device_library` fazem algo nesta versão;
/// `master_db` aparece em Ajustes como "em breve" e não pode ser ligado.
const KNOWN: [&str; 3] = ["pendrive", "device_library", "master_db"];
const AVAILABLE: [&str; 2] = ["pendrive", "device_library"];

pub(crate) fn config_dir(app: &AppHandle) -> Result<PathBuf, IpcError> {
    app.path()
        .app_config_dir()
        .map_err(|e| IpcError::internal(&e.to_string()))
}

// ---- Recursos experimentais ----

#[derive(Debug, Serialize, Deserialize, Default)]
struct Flags(BTreeMap<String, bool>);

fn flags_file(app: &AppHandle) -> Result<PathBuf, IpcError> {
    Ok(config_dir(app)?.join("experimental.json"))
}

fn read_flags(app: &AppHandle) -> Flags {
    flags_file(app)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn is_on(app: &AppHandle, id: &str) -> bool {
    AVAILABLE.contains(&id) && read_flags(app).0.get(id).copied().unwrap_or(false)
}

pub(crate) fn require(app: &AppHandle, id: &str) -> Result<(), IpcError> {
    if is_on(app, id) {
        Ok(())
    } else {
        Err(IpcError::new(
            "experimental-off",
            "o recurso experimental está desligado",
        ))
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct ExperimentalItem {
    id: &'static str,
    /// O recurso já existe nesta versão? (Os demais aparecem como "em breve".)
    available: bool,
    enabled: bool,
}

#[tauri::command]
pub(crate) fn experimental_state(app: AppHandle) -> Vec<ExperimentalItem> {
    KNOWN
        .iter()
        .map(|id| ExperimentalItem {
            id,
            available: AVAILABLE.contains(id),
            enabled: is_on(&app, id),
        })
        .collect()
}

#[tauri::command]
pub(crate) fn experimental_set(app: AppHandle, id: String, enabled: bool) -> Result<(), IpcError> {
    if !AVAILABLE.contains(&id.as_str()) {
        return Err(IpcError::not_found("recurso experimental desconhecido"));
    }
    let mut flags = read_flags(&app);
    flags.0.insert(id, enabled);
    let path = flags_file(&app)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| IpcError::io(&e))?;
    }
    let json = serde_json::to_string(&flags).map_err(|e| IpcError::internal(&e.to_string()))?;
    fs::write(path, json).map_err(|e| IpcError::io(&e))
}

// ---- Chave ----

#[derive(Debug, Serialize)]
pub(crate) struct KeyStatus {
    /// Impressão curta (não secreta); `None` quando o computador ainda não tem chave.
    fingerprint: Option<String>,
    /// Quando a chave foi criada (`AAAA-MM-DD`), pela data do arquivo.
    created: Option<String>,
    /// Quantos pendrives conhecidos foram assinados com esta chave.
    pendrives: usize,
}

fn key_status_of(dir: &Path) -> Result<KeyStatus, IpcError> {
    let Some(k) = key::load(dir).map_err(key_error)? else {
        return Ok(KeyStatus {
            fingerprint: None,
            created: None,
            pendrives: 0,
        });
    };
    let created = fs::metadata(dir.join(key::KEY_FILE))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| jiff::Timestamp::try_from(t).ok())
        .map(|t| t.to_string().chars().take(10).collect());
    Ok(KeyStatus {
        pendrives: pd_known::count_for(dir, &k.fingerprint()),
        fingerprint: Some(k.fingerprint()),
        created,
    })
}

/// Um pendrive que o registro liga à chave de hoje.
#[derive(Debug, Serialize)]
pub(crate) struct KnownPendrive {
    id: String,
    label: String,
    /// `AAAA-MM-DD`.
    prepared: String,
    tracks: Option<u32>,
    last_applied: Option<String>,
    /// Está conectado agora e a assinatura do marcador conferiu com a chave.
    verified: bool,
}

/// Pendrives que a chave de hoje reconhece: os que este computador preparou ou aplicou com ela.
/// A assinatura só é conferida nos conectados (`verified`); os demais aparecem como desconectados.
#[tauri::command]
pub(crate) fn pendrive_known_list(app: AppHandle) -> Result<Vec<KnownPendrive>, IpcError> {
    require(&app, "pendrive")?;
    let dir = config_dir(&app)?;
    let Some(k) = key::load(&dir).map_err(key_error)? else {
        return Ok(Vec::new());
    };
    let fingerprint = k.fingerprint();
    let mut connected = std::collections::BTreeSet::new();
    let disks = Disks::new_with_refreshed_list();
    for disk in usb_disk::candidates(&disks) {
        if let Ok(m) = open(disk.mount_point(), &k) {
            connected.insert(m.id);
        }
    }
    let mut out: Vec<KnownPendrive> = pd_known::load(&dir)
        .into_iter()
        .filter(|(_, r)| r.key_fingerprint == fingerprint)
        .map(|(id, r)| KnownPendrive {
            verified: connected.contains(&id),
            id,
            label: r.label,
            prepared: r.prepared,
            tracks: r.tracks,
            last_applied: r.last_applied,
        })
        .collect();
    out.sort_by(|a, b| {
        b.prepared
            .cmp(&a.prepared)
            .then_with(|| a.label.cmp(&b.label))
    });
    Ok(out)
}

/// Tamanho máximo de um arquivo de chave (a chave exportada tem ~90 caracteres).
const KEY_FILE_MAX: u64 = 4096;

/// Grava o texto da chave num arquivo escolhido pelo DJ (leitura só do dono, onde o sistema permite).
/// Cria a chave se ainda não existir, como o "Exportar".
#[tauri::command]
pub(crate) fn pendrive_key_save_file(app: AppHandle, path: PathBuf) -> Result<(), IpcError> {
    require(&app, "pendrive")?;
    let k = key::load_or_create(&config_dir(&app)?).map_err(key_error)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&path).map_err(|e| IpcError::io(&e))?;
    std::io::Write::write_all(&mut file, k.export_text().as_bytes()).map_err(|e| IpcError::io(&e))
}

/// Lê o texto de um arquivo de chave escolhido pelo DJ, para ele conferir e importar. Não
/// importa nada: o fluxo normal (prévia com as duas impressões e confirmação) continua valendo.
#[tauri::command]
pub(crate) fn pendrive_key_read_file(app: AppHandle, path: PathBuf) -> Result<String, IpcError> {
    require(&app, "pendrive")?;
    let meta = fs::metadata(&path).map_err(|e| IpcError::io(&e))?;
    if !meta.is_file() || meta.len() > KEY_FILE_MAX {
        return Err(IpcError::new(
            "pendrive-key-format",
            "o arquivo não parece uma chave do DJPro",
        ));
    }
    fs::read_to_string(&path)
        .map(|text| text.trim().to_owned())
        .map_err(|_| {
            IpcError::new(
                "pendrive-key-format",
                "o arquivo não parece uma chave do DJPro",
            )
        })
}

fn key_error(e: KeyError) -> IpcError {
    tracing::warn!(error = %e, "erro na chave do pendrive");
    IpcError::new(e.code(), &e.to_string())
}

#[tauri::command]
pub(crate) fn pendrive_key_status(app: AppHandle) -> Result<KeyStatus, IpcError> {
    require(&app, "pendrive")?;
    key_status_of(&config_dir(&app)?)
}

/// Texto da chave para o DJ guardar. Cria a chave se ainda não existir (é a primeira vez que
/// ela faz falta). Nunca vai para log.
#[tauri::command]
pub(crate) fn pendrive_key_export(app: AppHandle) -> Result<String, IpcError> {
    require(&app, "pendrive")?;
    let k = key::load_or_create(&config_dir(&app)?).map_err(key_error)?;
    Ok(k.export_text())
}

#[derive(Debug, Serialize)]
pub(crate) struct KeyImportPreview {
    /// Impressão da chave atual, se houver.
    current: Option<String>,
    /// Impressão da chave que seria importada.
    incoming: String,
    /// Importar trocaria uma chave diferente da atual.
    replaces: bool,
}

#[tauri::command]
pub(crate) fn pendrive_key_import_preview(
    app: AppHandle,
    text: String,
) -> Result<KeyImportPreview, IpcError> {
    require(&app, "pendrive")?;
    let incoming = PendriveKey::parse_export(&text).map_err(key_error)?;
    let current = key::load(&config_dir(&app)?).map_err(key_error)?;
    Ok(KeyImportPreview {
        replaces: current.as_ref().is_some_and(|c| *c != incoming),
        current: current.map(|c| c.fingerprint()),
        incoming: incoming.fingerprint(),
    })
}

/// Importa a chave. `replace` só é verdadeiro depois que a UI mostrou as duas impressões e o
/// DJ confirmou.
#[tauri::command]
pub(crate) fn pendrive_key_import(
    app: AppHandle,
    text: String,
    replace: bool,
) -> Result<KeyStatus, IpcError> {
    require(&app, "pendrive")?;
    let dir = config_dir(&app)?;
    key::import(&dir, &text, replace).map_err(key_error)?;
    key_status_of(&dir)
}

// ---- Pendrives conectados ----

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DriveStatus {
    /// Preparado pelo DJPro e assinado com a chave deste computador.
    Djpro,
    /// Vazio e sem vestígios do Rekordbox: pode ser preparado.
    New,
    /// Recusado; `reason` traz o código do motivo.
    Refused,
}

#[derive(Debug, Serialize)]
pub(crate) struct Drive {
    /// Raiz do volume (`E:\`, `/Volumes/X`).
    mount: String,
    label: String,
    filesystem: String,
    /// Tabela de partição (`mbr`, `gpt` ou `unknown`). Com `gpt` a UI avisa: aparelhos antigos
    /// podem não ler (spec §14.2.8). Só aviso, nunca impede o uso.
    partition: &'static str,
    total: u64,
    free: u64,
    status: DriveStatus,
    /// Código do motivo da recusa (`erro-<código>` na UI).
    reason: Option<&'static str>,
    /// Data de preparo (`AAAA-MM-DD`) dos pendrives DJPro.
    created: Option<String>,
    /// Faixas na última aplicação deste computador (do registro local; `None` se nunca aplicou).
    tracks: Option<u32>,
    /// Quando foi a última aplicação (instante UTC `AAAA-MM-DDTHH:MM:SSZ`, ou só a data em registros antigos).
    last_applied: Option<String>,
}

fn classify(
    root: &Path,
    fs_name: &str,
    key: Option<&PendriveKey>,
) -> (DriveStatus, Option<&'static str>, Option<String>) {
    let filesystem = FileSystem::parse(fs_name);
    if !filesystem.is_supported() {
        return (DriveStatus::Refused, Some("pendrive-filesystem"), None);
    }
    if volume::marker_path(root).exists() {
        return match key {
            None => (DriveStatus::Refused, Some("pendrive-no-key"), None),
            Some(k) => match open(root, k) {
                Ok(m) => (DriveStatus::Djpro, None, Some(m.created)),
                Err(e) => (DriveStatus::Refused, Some(e.code()), None),
            },
        };
    }
    match traces::find(root) {
        Ok(found) if found.is_empty() => (DriveStatus::New, None, None),
        Ok(_) => (
            DriveStatus::Refused,
            Some("pendrive-rekordbox-traces"),
            None,
        ),
        Err(_) => (DriveStatus::Refused, Some("io"), None),
    }
}

/// Lê uma lista de volumes removíveis. Só leitura: nada é criado nem alterado.
#[tauri::command]
pub(crate) fn pendrive_list(app: AppHandle) -> Result<Vec<Drive>, IpcError> {
    require(&app, "pendrive")?;
    let key = key::load(&config_dir(&app)?).map_err(key_error)?;
    let disks = Disks::new_with_refreshed_list();
    let mut out = Vec::new();
    for disk in usb_disk::candidates(&disks) {
        let root = disk.mount_point();
        let fs_name = disk.file_system().to_string_lossy().into_owned();
        let (status, reason, created) = classify(root, &fs_name, key.as_ref());
        let label = disk.name().to_string_lossy().into_owned();
        // Pendrive que a chave abre: entra no registro (cobre os preparados antes do registro).
        let mut tracks = None;
        let mut last_applied = None;
        if let (DriveStatus::Djpro, Some(k), Ok(dir)) = (&status, key.as_ref(), config_dir(&app))
            && let Ok(m) = open(root, k)
        {
            pd_known::update(&dir, &m.id, |r| {
                r.label.clone_from(&label);
                r.prepared.clone_from(&m.created);
                r.key_fingerprint = k.fingerprint();
            });
            if let Some(r) = pd_known::load(&dir).get(&m.id) {
                tracks = r.tracks;
                last_applied.clone_from(&r.last_applied);
            }
        }
        // Só quem pode ser usado precisa da tabela (a consulta ao sistema leva um instante).
        let partition = if status == DriveStatus::Refused {
            partition::PartitionScheme::Unknown
        } else {
            partition::detect(root)
        };
        out.push(Drive {
            mount: root.to_string_lossy().into_owned(),
            label,
            filesystem: fs_name,
            partition: partition.code(),
            total: disk.total_space(),
            free: disk.available_space(),
            status,
            reason,
            created,
            tracks,
            last_applied,
        });
    }
    Ok(out)
}

/// Volume removível que o sistema lista: raiz, sistema de arquivos, rótulo e espaço livre.
/// Nunca confia num caminho vindo da UI sem conferir com a lista do sistema.
pub(crate) struct Removable {
    pub root: PathBuf,
    pub filesystem: FileSystem,
    pub label: String,
    pub free: u64,
}

pub(crate) fn find_removable(mount: &str) -> Result<Removable, IpcError> {
    let root = PathBuf::from(mount);
    let disks = Disks::new_with_refreshed_list();
    let disk = usb_disk::find(&disks, &root)
        .ok_or_else(|| IpcError::not_found("o pendrive não está mais conectado"))?;
    Ok(Removable {
        filesystem: FileSystem::parse(&disk.file_system().to_string_lossy()),
        label: disk.name().to_string_lossy().into_owned(),
        free: disk.available_space(),
        root,
    })
}

/// Prepara um pendrive novo. Cria a chave deste computador se ainda não houver. A guarda confere
/// tudo de novo antes de gravar: a lista pode estar velha.
#[tauri::command]
pub(crate) fn pendrive_prepare(app: AppHandle, mount: String) -> Result<Drive, IpcError> {
    require(&app, "pendrive")?;
    let root = PathBuf::from(&mount);
    // Só volumes que o sistema lista como removíveis: nunca um caminho qualquer vindo da UI.
    let disks = Disks::new_with_refreshed_list();
    let disk = usb_disk::find(&disks, &root)
        .ok_or_else(|| IpcError::not_found("o pendrive não está mais conectado"))?;
    let fs_name = disk.file_system().to_string_lossy().into_owned();
    let k = key::load_or_create(&config_dir(&app)?).map_err(key_error)?;
    let today: String = jiff::Timestamp::now()
        .to_string()
        .chars()
        .take(10)
        .collect();
    let marker = prepare(
        &root,
        &FileSystem::parse(&fs_name),
        &k,
        env!("CARGO_PKG_VERSION"),
        &today,
    )
    .map_err(|e| {
        tracing::warn!(error = %e, "não foi possível preparar o pendrive");
        IpcError::new(e.code(), &e.to_string())
    })?;
    let label = disk.name().to_string_lossy().into_owned();
    pd_known::update(&config_dir(&app)?, &marker.id, |r| {
        r.label.clone_from(&label);
        r.prepared.clone_from(&marker.created);
        r.key_fingerprint = k.fingerprint();
    });
    Ok(Drive {
        partition: partition::detect(&root).code(),
        mount,
        label,
        filesystem: fs_name,
        total: disk.total_space(),
        free: disk.available_space(),
        status: DriveStatus::Djpro,
        reason: None,
        created: Some(marker.created),
        tracks: None,
        last_applied: None,
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn key() -> PendriveKey {
        PendriveKey::from_bytes([7; 32])
    }

    #[test]
    fn new_drive_is_preparable_and_then_becomes_djpro() {
        let dir = tempfile::tempdir().expect("pasta temporária");
        let (status, reason, _) = classify(dir.path(), "exFAT", Some(&key()));
        assert!(matches!(status, DriveStatus::New));
        assert!(reason.is_none());

        prepare(
            dir.path(),
            &FileSystem::ExFat,
            &key(),
            "0.0.0",
            "2026-12-06",
        )
        .expect("prepara o pendrive");
        let (status, _, created) = classify(dir.path(), "exFAT", Some(&key()));
        assert!(matches!(status, DriveStatus::Djpro));
        assert_eq!(created.as_deref(), Some("2026-12-06"));
    }

    #[test]
    fn refuses_other_filesystems_rekordbox_traces_and_foreign_keys() {
        let dir = tempfile::tempdir().expect("pasta temporária");
        let (_, reason, _) = classify(dir.path(), "NTFS", Some(&key()));
        assert_eq!(reason, Some("pendrive-filesystem"));

        std::fs::create_dir(dir.path().join("PIONEER")).expect("cria PIONEER");
        let (status, reason, _) = classify(dir.path(), "exFAT", Some(&key()));
        assert!(matches!(status, DriveStatus::Refused));
        assert_eq!(reason, Some("pendrive-rekordbox-traces"));

        let other = tempfile::tempdir().expect("pasta temporária");
        prepare(
            other.path(),
            &FileSystem::ExFat,
            &key(),
            "0.0.0",
            "2026-12-06",
        )
        .expect("prepara o pendrive");
        let foreign = PendriveKey::from_bytes([9; 32]);
        let (status, reason, _) = classify(other.path(), "exFAT", Some(&foreign));
        assert!(matches!(status, DriveStatus::Refused));
        assert_eq!(reason, Some("pendrive-marker-signature"));
        let (_, reason, _) = classify(other.path(), "exFAT", None);
        assert_eq!(reason, Some("pendrive-no-key"));
    }
}
