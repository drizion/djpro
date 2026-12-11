use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("falha de E/S em {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// O destino já existe: o pacote nunca sobrescreve.
    #[error("o pacote já existe: {0}")]
    Exists(PathBuf),
    #[error("não é um pacote do DJPro (ou é de uma versão mais nova)")]
    NotAPackage,
    #[error("pacote corrompido: {0}")]
    Corrupt(String),
    #[error("cancelado")]
    Canceled,
    #[error(transparent)]
    Db(#[from] djpro_db::Error),
    #[error("zip: {0}")]
    Zip(#[from] zip::result::ZipError),
}

impl Error {
    pub(crate) fn io(path: &std::path::Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }

    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io { .. } | Self::Zip(_) => "io",
            Self::Exists(_) => "package-exists",
            Self::NotAPackage => "package-invalid",
            Self::Corrupt(_) => "package-corrupt",
            Self::Canceled => "canceled",
            Self::Db(e) => e.code(),
        }
    }
}
