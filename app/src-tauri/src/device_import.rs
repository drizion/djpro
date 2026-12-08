//! Importar a biblioteca de um pendrive do Rekordbox (spec §14.2.9, experimental).
//!
//! O pendrive é aberto **só para leitura** (`djpro-pendrive-guard::readonly`) e só com o recurso
//! `device_library` ligado. O que muda é a biblioteca do DJPro, sempre com histórico.

#![allow(clippy::needless_pass_by_value)]

use std::path::PathBuf;

use djpro_device_import::{Error, Summary, apply, build_plan};
use serde::Serialize;
use sysinfo::Disks;
use tauri::{AppHandle, State};

use crate::{
    error::{IpcError, IpcResult},
    pendrive::require,
    state::AppState,
    usb_disk,
};

const FEATURE: &str = "device_library";

fn to_ipc(e: &Error) -> IpcError {
    tracing::warn!(error = %e, "importação do pendrive do Rekordbox");
    IpcError::new(e.code(), &e.to_string())
}

/// Só volumes que o sistema oferece como pendrive (removíveis ou USB): nunca um caminho
/// qualquer vindo da UI.
fn removable_root(mount: &str) -> IpcResult<djpro_pendrive_guard::RekordboxSource> {
    let root = PathBuf::from(mount);
    let disks = Disks::new_with_refreshed_list();
    usb_disk::find(&disks, &root)
        .ok_or_else(|| IpcError::not_found("o pendrive não está mais conectado"))?;
    djpro_pendrive_guard::open_readonly(&root).map_err(|e| to_ipc(&e.into()))
}

/// Um pendrive com biblioteca do Rekordbox que dá para importar.
#[derive(Debug, Serialize)]
pub(crate) struct ImportDrive {
    mount: String,
    label: String,
    filesystem: String,
    total: u64,
    /// Tem `export.pdb` e/ou `exportLibrary.db`.
    pdb: bool,
    one_library: bool,
}

/// Lista os pendrives conectados que têm uma biblioteca do Rekordbox. Só lê: não abre nenhum
/// arquivo além de conferir se as pastas existem.
#[tauri::command]
pub(crate) fn device_import_list(app: AppHandle) -> IpcResult<Vec<ImportDrive>> {
    require(&app, FEATURE)?;
    let disks = Disks::new_with_refreshed_list();
    Ok(usb_disk::candidates(&disks)
        .into_iter()
        .filter_map(|d| {
            let src = djpro_pendrive_guard::open_readonly(d.mount_point()).ok()?;
            let f = src.formats();
            Some(ImportDrive {
                mount: d.mount_point().to_string_lossy().into_owned(),
                label: d.name().to_string_lossy().into_owned(),
                filesystem: d.file_system().to_string_lossy().into_owned(),
                total: d.total_space(),
                pdb: f.pdb,
                one_library: f.one_library,
            })
        })
        .collect())
}

/// Mostra o que a importação faria, sem gravar nada (nem no pendrive, nem na biblioteca).
#[tauri::command]
pub(crate) fn device_import_preview(
    app: AppHandle,
    state: State<'_, AppState>,
    mount: String,
    overwrite: bool,
) -> IpcResult<Summary> {
    require(&app, FEATURE)?;
    let source = removable_root(&mount)?;
    let mut out = None;
    state.with_db(|c| {
        out = Some(build_plan(c, &source, overwrite));
        Ok(())
    })?;
    match out {
        Some(Ok(plan)) => Ok(plan.summary()),
        Some(Err(e)) => Err(to_ipc(&e)),
        None => Err(IpcError::no_workspace()),
    }
}

/// Importa para a biblioteca as faixas do pendrive que já estão nela: metadados (só o que está
/// vazio, a menos que `overwrite`), cues, grade e playlists. Tudo no histórico, desfazível.
/// O plano é refeito aqui, a partir do pendrive como está agora. Com `copy_new`, copia antes o
/// áudio das faixas novas para a pasta de músicas da biblioteca (um lote no histórico) e as
/// importa junto.
#[tauri::command]
pub(crate) fn device_import_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    mount: String,
    overwrite: bool,
    copy_new: bool,
) -> IpcResult<Summary> {
    require(&app, FEATURE)?;
    let source = removable_root(&mount)?;
    let now = jiff::Timestamp::now().as_second();
    let mut out = None;
    state.with_db(|c| {
        out = Some(import(c, &source, overwrite, copy_new, now));
        Ok(())
    })?;
    match out {
        Some(Ok(summary)) => Ok(summary),
        Some(Err(e)) => Err(to_ipc(&e)),
        None => Err(IpcError::no_workspace()),
    }
}

fn import(
    c: &mut rusqlite::Connection,
    source: &djpro_pendrive_guard::RekordboxSource,
    overwrite: bool,
    copy_new: bool,
    now: i64,
) -> Result<Summary, Error> {
    let mut plan = build_plan(c, source, overwrite)?;
    let mut copied = 0;
    if copy_new && plan.summary().new > 0 {
        copied = djpro_device_import::copy_new(c, source, &plan, now)?.copied;
        plan = build_plan(c, source, overwrite)?;
    }
    let mut summary = apply(c, &plan, now)?;
    summary.copied = copied;
    Ok(summary)
}
