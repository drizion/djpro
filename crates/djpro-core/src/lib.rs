//! Núcleo de domínio do DJPro.
//!
//! Este crate não faz I/O de áudio, banco ou interface. Ele define:
//! - os tipos do domínio ([`model`], [`ids`]);
//! - a área de trabalho e o arquivo `.djpro` ([`workspace`]);
//! - os contratos de tarefas longas ([`jobs`]) e de histórico ([`history`]).
//!
//! Os demais crates dependem deste, nunca o contrário. Ver `docs/ARQUITETURA.md`.

pub mod error;
pub mod history;
pub mod ids;
pub mod jobs;
pub mod keys;
pub mod model;
pub mod workspace;

pub use error::{Error, Result};
