//! Atualização do aplicativo pelas Releases do GitHub.
//!
//! Como funciona:
//! 1. o app lê `latest.json` (publicado pelo workflow de release na tag `atualizador`), que lista,
//!    para cada sistema e arquitetura (`windows-x86_64`, `darwin-aarch64`, `linux-x86_64`…), o
//!    arquivo certo e a assinatura dele;
//! 2. o plugin escolhe a entrada do sistema em que o app roda, baixa o arquivo e **confere a
//!    assinatura** com a chave pública do `tauri.conf.json` antes de instalar;
//! 3. a instalação é a do sistema: instalador NSIS no Windows, troca do `.app` no macOS e troca do
//!    `AppImage` no Linux. Quem instalou por `.deb` ou `.rpm` precisa baixar o pacote novo à mão
//!    (o gerenciador do sistema é que atualiza esses), então a UI oferece a página da release.
//!
//! A UI só conversa com estes comandos; nenhum download passa pela interface.

#![allow(clippy::needless_pass_by_value)]

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::error::{IpcError, IpcResult};

/// Página das releases (destino do "baixar manualmente").
const RELEASES_URL: &str = "https://github.com/drizion/djpro/releases";

/// Atualização achada e ainda não instalada.
#[derive(Default)]
pub(crate) struct PendingUpdate(Mutex<Option<Update>>);

#[derive(Debug, Serialize)]
pub(crate) struct UpdateInfo {
    /// Versão nova, ex.: `0.2.0`.
    version: String,
    /// Versão em uso.
    current: String,
    /// Notas da release (Markdown), se houver.
    notes: Option<String>,
    /// O app sabe se atualizar sozinho aqui? `false` em instalações `.deb`/`.rpm` do Linux.
    can_install: bool,
}

#[derive(Debug, Clone, Serialize)]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

fn fail(stage: &str, e: &impl std::fmt::Display) -> IpcError {
    // Sem internet é normal (e frequente): só ERROR/WARN de verdade vão para a telemetria.
    tracing::info!(error = %e, stage, "atualização não concluída");
    IpcError {
        code: "update-failed",
        detail: format!("{stage}: {e}"),
    }
}

/// No Linux o plugin só troca o `AppImage`; fora dele (pacote do sistema) só avisa.
fn can_self_update() -> bool {
    if cfg!(target_os = "linux") {
        std::env::var_os("APPIMAGE").is_some()
    } else {
        true
    }
}

/// Procura uma versão mais nova. `None` = já está na última.
#[tauri::command]
pub(crate) async fn update_check(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> IpcResult<Option<UpdateInfo>> {
    let updater = app.updater().map_err(|e| fail("configuração", &e))?;
    let found = updater.check().await.map_err(|e| fail("consulta", &e))?;
    let info = found.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone(),
        can_install: can_self_update(),
    });
    *pending
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = found;
    Ok(info)
}

/// Baixa e instala a versão achada por [`update_check`]. Emite `update://progress`.
/// No Windows o instalador fecha o app sozinho; nos demais a UI chama [`update_restart`].
#[tauri::command]
pub(crate) async fn update_install(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> IpcResult<()> {
    let update = pending
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
        .ok_or_else(|| IpcError::not_found("nenhuma atualização pendente"))?;
    if !can_self_update() {
        return Err(IpcError {
            code: "update-manual",
            detail: "instalação por pacote do sistema".into(),
        });
    }
    let mut downloaded: u64 = 0;
    let emitter = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = emitter.emit("update://progress", Progress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|e| {
            // Assinatura inválida ou arquivo corrompido merece atenção: sobe como aviso.
            tracing::warn!(error = %e, version = %update.version, "falha ao instalar a atualização");
            IpcError {
                code: "update-failed",
                detail: e.to_string(),
            }
        })
}

/// Reinicia o app (depois de [`update_install`]).
#[tauri::command]
pub(crate) fn update_restart(app: AppHandle) {
    app.restart();
}

/// Abre a página das releases no navegador.
#[tauri::command]
pub(crate) fn update_open_releases() -> IpcResult<()> {
    open::that(RELEASES_URL).map_err(|e| IpcError::internal(&e.to_string()))
}
