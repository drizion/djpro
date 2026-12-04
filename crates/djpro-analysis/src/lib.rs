//! Análise de sinal: assinatura (hash do áudio + fingerprint) e, futuramente, BPM e beatgrid,
//! tom, energia/drop, loudness (EBU R128) e características para similaridade.
//!
//! Funções puras sobre PCM: sem I/O, sem banco. Os módulos em `djpro-modules` chamam estas
//! funções e transformam o resultado em sugestões.

pub mod bpm;
pub mod energy;
pub mod genre;
pub mod key;
pub mod loudness;
pub mod signature;
pub mod similarity;
pub mod timbre;

/// Erros de análise.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("áudio curto demais para analisar ({0} ms)")]
    TooShort(u64),
    #[error("falha na fingerprint: {0}")]
    Fingerprint(String),
}
