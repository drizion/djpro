//! Erro serializável enviado à UI. A UI mostra `t("erro-" + code)`; `detail` vai só para o log.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct IpcError {
    pub code: &'static str,
    pub detail: String,
}

impl IpcError {
    /// Erro com código estável vindo de outro crate (`code()` das guardas).
    pub(crate) fn new(code: &'static str, detail: &str) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    pub(crate) fn io(e: &std::io::Error) -> Self {
        Self {
            code: "io",
            detail: e.to_string(),
        }
    }

    pub(crate) fn no_workspace() -> Self {
        Self {
            code: "no-workspace",
            detail: "nenhuma área de trabalho aberta".into(),
        }
    }

    pub(crate) fn not_found(detail: &str) -> Self {
        Self {
            code: "not-found",
            detail: detail.into(),
        }
    }

    pub(crate) fn internal(detail: &str) -> Self {
        Self {
            code: "desconhecido",
            detail: detail.into(),
        }
    }

    pub(crate) fn scan_running() -> Self {
        Self {
            code: "scan-running",
            detail: "já existe um escaneamento em andamento".into(),
        }
    }
}

impl From<djpro_core::Error> for IpcError {
    fn from(e: djpro_core::Error) -> Self {
        tracing::warn!(error = %e, "erro do núcleo");
        Self {
            code: e.code(),
            detail: e.to_string(),
        }
    }
}

impl From<djpro_db::Error> for IpcError {
    fn from(e: djpro_db::Error) -> Self {
        // Valor recusado na validação é erro de entrada, não do app (RUST-8/D).
        if matches!(e, djpro_db::Error::Invalid { .. }) {
            tracing::info!(error = %e, "valor recusado pelo banco");
        } else {
            tracing::warn!(error = %e, "erro de banco");
        }
        Self {
            code: e.code(),
            detail: e.to_string(),
        }
    }
}

impl From<djpro_scan::Error> for IpcError {
    fn from(e: djpro_scan::Error) -> Self {
        tracing::error!(error = %e, "erro no escaneamento");
        let code = match e {
            djpro_scan::Error::Glob { .. } => "invalid-exclude",
            _ => "io",
        };
        Self {
            code,
            detail: e.to_string(),
        }
    }
}

impl From<djpro_tags::Error> for IpcError {
    fn from(e: djpro_tags::Error) -> Self {
        // Arquivo do usuário ilegível ou sem permissão de escrita: a UI mostra o código.
        tracing::info!(error = %e, "erro de tags");
        Self {
            code: e.code(),
            detail: e.to_string(),
        }
    }
}

impl From<djpro_audio::Error> for IpcError {
    fn from(e: djpro_audio::Error) -> Self {
        // Decodificação/formato de arquivo do usuário não é bug do app (RUST-7/J/9). Só cache
        // inválido indica problema nosso.
        if matches!(e, djpro_audio::Error::BadCache) {
            tracing::warn!(error = %e, "erro de áudio");
        } else {
            tracing::info!(error = %e, "erro de áudio");
        }
        Self {
            code: e.code(),
            detail: e.to_string(),
        }
    }
}

pub(crate) type IpcResult<T> = Result<T, IpcError>;
