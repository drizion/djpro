//! Importar a biblioteca de um pendrive do Rekordbox (spec §14.2.9, experimental).
//!
//! O pendrive é aberto **só para leitura** (`djpro-pendrive-guard::readonly`) e só com o recurso
//! `device_library` ligado. O que muda é a biblioteca do DJPro, sempre com histórico.

#![allow(clippy::needless_pass_by_value)]

use std::path::PathBuf;

use djpro_device_import::{Error, Summary, apply, build_plan};
use sysinfo::Disks;
use tauri::{AppHandle, State};

use crate::{
    error::{IpcError, IpcResult},
    pendrive::require,
    state::AppState,
};

const FEATURE: &str = "device_library";

fn to_ipc(e: &Error) -> IpcError {
    tracing::warn!(error = %e, "importação do pendrive do Rekordbox");
    IpcError::new(e.code(), &e.to_string())
}

/// Só volumes que o sistema lista como removíveis: nunca um caminho qualquer vindo da UI.
fn removable_root(mount: &str) -> IpcResult<djpro_pendrive_guard::RekordboxSource> {
    let root = PathBuf::from(mount);
    let disks = Disks::new_with_refreshed_list();
    if !disks
        .list()
        .iter()
        .any(|d| d.is_removable() && d.mount_point() == root)
    {
        return Err(IpcError::not_found("o pendrive não está mais conectado"));
    }
    djpro_pendrive_guard::open_readonly(&root).map_err(|e| to_ipc(&e.into()))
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
/// O plano é refeito aqui, a partir do pendrive como está agora.
#[tauri::command]
pub(crate) fn device_import_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    mount: String,
    overwrite: bool,
) -> IpcResult<Summary> {
    require(&app, FEATURE)?;
    let source = removable_root(&mount)?;
    let now = jiff::Timestamp::now().as_second();
    let mut out = None;
    state.with_db(|c| {
        out = Some(build_plan(c, &source, overwrite).and_then(|plan| apply(c, &plan, now)));
        Ok(())
    })?;
    match out {
        Some(Ok(summary)) => Ok(summary),
        Some(Err(e)) => Err(to_ipc(&e)),
        None => Err(IpcError::no_workspace()),
    }
}
