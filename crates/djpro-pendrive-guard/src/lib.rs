//! Guarda do **Pendrive DJPro** (spec §14.2.8, experimental): decide *qual* pendrive o DJPro pode
//! abrir, antes de qualquer leitura ou escrita dos formatos (`djpro-pendrive`).
//!
//! Regras (spec):
//!
//! - o DJPro só abre pendrive **preparado por ele**: com o marcador `.djpro/pendrive.json`,
//!   assinado com a chave guardada só no DJPro ([`key`], [`marker`]);
//! - só prepara pendrive **sem vestígio do Rekordbox** ([`traces`]) e em FAT32 ou exFAT
//!   ([`filesystem`]); **nunca formata**; avisa se a tabela de partição for GPT ([`partition`]);
//! - fora `PIONEER` e `Contents` (exigidas pelos players), o DJPro **só cria `.djpro/`** na raiz;
//! - na dúvida, recusa. Os erros trazem um código estável (`code()`) para a UI explicar o motivo.
//!
//! Há uma segunda via, só de **leitura**: [`readonly`] abre um pendrive que já passou pelo
//! Rekordbox (spec §14.2.9, experimental), sem nenhuma função de escrita.
//!
//! O que o marcador prova: que **este DJPro** preparou o pendrive. Ele não prende o pendrive a um
//! volume físico: um marcador copiado para outro pendrive continuaria assinado. A conferência de
//! que o pendrive ainda é o da cópia de trabalho (spec §14.2.8, item 4) é outra camada.

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod durable;
pub mod eject;
pub mod filesystem;
mod hex;
pub mod key;
pub mod marker;
pub mod partition;
pub mod readonly;
pub mod sync;
pub mod traces;
pub mod volume;

pub use eject::{EjectOutcome, eject};
pub use filesystem::FileSystem;
pub use key::{KeyError, PendriveKey};
pub use marker::{DJPRO_DIR, MARKER_FILE, Marker, MarkerError};
pub use partition::PartitionScheme;
pub use readonly::{Formats, ReadOnlyError, RekordboxSource, open_readonly};
pub use volume::{OpenError, PrepareError, open, prepare};
