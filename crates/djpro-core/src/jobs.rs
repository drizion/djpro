//! Contrato de tarefas longas (spec §4.3).
//!
//! Toda operação demorada (escanear, analisar, converter, exportar, gravar tags) roda como um
//! job com prioridade, progresso e cancelamento. A fila e as threads ficam no runtime do app;
//! aqui ficam só os tipos e o protocolo, para que qualquer crate possa reportar progresso.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use serde::{Deserialize, Serialize};

/// Quanto mais alto, antes roda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum JobPriority {
    Background,
    Foreground,
    /// Ex.: analisar a faixa visível no Garimpo.
    Interactive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Done,
    Failed,
    Canceled,
}

/// Progresso enviado para a UI (evento `job://progress`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct JobProgress {
    pub done: u64,
    pub total: Option<u64>,
    /// Chave i18n da etapa atual, ex.: `job-scan-reading`.
    pub stage_key: String,
}

/// Sinal de cancelamento cooperativo. Jobs consultam [`CancelToken::is_canceled`]
/// entre itens e saem limpando o que fizeram pela metade.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_canceled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Destino dos relatórios de progresso. Implementado pelo app (emite eventos) e por testes.
pub trait ProgressSink: Send + Sync {
    fn report(&self, progress: JobProgress);
}

/// Descarta o progresso (CLI silenciosa, testes).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoProgress;

impl ProgressSink for NoProgress {
    fn report(&self, _: JobProgress) {}
}
