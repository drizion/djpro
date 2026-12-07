//! Sincronização com o Pendrive DJPro: prévia, aplicar com backup e desfazer (spec §14.2.8).
//!
//! - [`plan`]: prévia do que mudaria (adicionar, substituir, descartar, conflitos);
//! - [`apply`]/[`restore`]: gravar com backup automático e voltar atrás;
//! - [`backup`]: listar e reter os 10 backups mais recentes de cada pendrive;
//! - [`trash`]: listar e trazer de volta o que foi para `.djpro/trash/`;
//! - [`manifest`]: o que o DJPro gravou no pendrive e a impressão digital do estado dele.

pub mod apply;
pub mod backup;
pub mod manifest;
pub mod plan;
#[cfg(test)]
mod testutil;
pub mod trash;

pub use apply::{
    Applied, ApplyError, ApplyOptions, Phase, Progress, apply, apply_with_progress, restore,
};
pub use plan::{Desired, DesiredCopy, DesiredFile, Plan, PlanError, foreign_audio, plan};
