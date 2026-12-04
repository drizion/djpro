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
    analyze_file(path).map(|a| a.signature)
}

/// O que sai do passe de análise de áudio de uma faixa.
#[derive(Debug, Clone)]
pub struct AudioAnalysis {
    pub signature: djpro_analysis::signature::Signature,
    /// Vetor de timbre para a similaridade (§7.6); `None` se a faixa tem som de menos.
    pub timbre: Option<Vec<f32>>,
}

/// Assinatura e timbre no mesmo passe de decodificação (spec §13.2).
///
/// # Errors
/// Arquivo ilegível, formato não suportado ou faixa com menos de 3 s.
pub fn analyze_file(path: &std::path::Path) -> Result<AudioAnalysis> {
    use djpro_analysis::{signature::SignatureBuilder, timbre::TimbreBuilder};
    let mut builders: Option<(SignatureBuilder, Option<TimbreBuilder>)> = None;
    let mut failure = None;
    decode_mono(path, |block, rate| {
        if failure.is_some() {
            return;
        }
        if builders.is_none() {
            match SignatureBuilder::new(rate) {
                Ok(b) => builders = Some((b, TimbreBuilder::new(rate).ok())),
                Err(e) => failure = Some(e),
            }
        }
        if let Some((sig, timbre)) = builders.as_mut() {
            sig.push(block);
            if let Some(t) = timbre.as_mut() {
                t.push(block);
            }
        }
    })?;
    if let Some(e) = failure {
        return Err(Error::Decode(e.to_string()));
    }
    let (sig, timbre) = builders.ok_or_else(|| Error::Decode("faixa sem áudio".into()))?;
    Ok(AudioAnalysis {
        signature: sig.finish().map_err(|e| Error::Decode(e.to_string()))?,
        timbre: timbre.and_then(|t| t.finish().ok()),
    })
}
