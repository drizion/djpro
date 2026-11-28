//! Erro do núcleo. Cada crate tem o seu `Error` (thiserror); só os binários usam `anyhow`.

use std::path::PathBuf;

/// Erros do domínio. As mensagens são para logs/desenvolvedores; a UI traduz pelo [`Error::code`].
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("falha de E/S em {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("arquivo de área de trabalho inválido ({path}): {source}")]
    WorkspaceParse {
        path: PathBuf,
        source: toml::de::Error,
    },

    #[error("falha ao serializar a área de trabalho: {0}")]
    WorkspaceSerialize(#[from] toml::ser::Error),

    #[error("versão de formato {found} não suportada (máximo {supported})")]
    UnsupportedFormat { found: u32, supported: u32 },

    #[error("extensão inválida: esperado .djpro, recebido {0}")]
    InvalidExtension(PathBuf),

    #[error("nota inválida: {0} (esperado 0 a 5)")]
    InvalidRating(u8),
}

impl Error {
    /// Código estável usado como chave de tradução na UI (`erro-<codigo>` nos arquivos .ftl).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::WorkspaceParse { .. } => "workspace-parse",
            Self::WorkspaceSerialize(_) => "workspace-serialize",
            Self::UnsupportedFormat { .. } => "workspace-format",
            Self::InvalidExtension(_) => "workspace-extension",
            Self::InvalidRating(_) => "invalid-rating",
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
