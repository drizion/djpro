//! Áudio: decodificação (symphonia) e geração de waveform (spec §10.7).
//!
//! Ainda por vir: reamostragem, codificação MP3 e reprodução de prévia.
//! Regra de desempenho: o áudio de uma faixa é decodificado **uma vez por job** e o PCM é
//! compartilhado por todos os módulos (spec §13.2).

mod decode;
pub mod waveform;

pub use decode::decode_mono;

/// Erros de áudio.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("formato não suportado: {0}")]
    Unsupported(String),
    #[error("falha ao decodificar: {0}")]
    Decode(String),
    #[error("waveform em cache inválida")]
    BadCache,
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    /// Código estável para a UI (`erro-<código>`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsupported(_) => "unsupported-format",
            Self::Decode(_) | Self::BadCache => "decode",
            Self::Io(_) => "io",
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
