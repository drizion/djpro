//! Áudio: decodificação (symphonia) e geração de waveform (spec §10.7).
//!
//! Ainda por vir: reamostragem, codificação MP3 e reprodução de prévia.
//! Regra de desempenho: o áudio de uma faixa é decodificado **uma vez por job** e o PCM é
//! compartilhado por todos os módulos (spec §13.2).

mod decode;
pub mod mp3;
pub mod waveform;

pub use decode::{decode_interleaved, decode_mono};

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

/// Assinatura de um arquivo (spec §7.4): decodifica **uma vez** e alimenta o hash do áudio e a
/// fingerprint no mesmo passe.
///
/// # Errors
/// Arquivo ilegível, formato não suportado ou faixa com menos de 3 s.
pub fn signature_of_file(path: &std::path::Path) -> Result<djpro_analysis::signature::Signature> {
    let mut builder: Option<djpro_analysis::signature::SignatureBuilder> = None;
    let mut failure = None;
    decode_mono(path, |block, rate| {
        if failure.is_some() {
            return;
        }
        if builder.is_none() {
            match djpro_analysis::signature::SignatureBuilder::new(rate) {
                Ok(b) => builder = Some(b),
                Err(e) => failure = Some(e),
            }
        }
        if let Some(b) = builder.as_mut() {
            b.push(block);
        }
    })?;
    if let Some(e) = failure {
        return Err(Error::Decode(e.to_string()));
    }
    builder
        .ok_or_else(|| Error::Decode("faixa sem áudio".into()))?
        .finish()
        .map_err(|e| Error::Decode(e.to_string()))
}
