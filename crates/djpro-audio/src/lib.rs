//! Áudio: decodificação (symphonia), reamostragem (rubato), codificação MP3 (LAME),
//! reprodução de prévia (cpal) e geração de waveform em várias resoluções.
//!
//! Status: esqueleto. Implementação prevista na Fase 1 (spec §20).
//! Regra de desempenho: o áudio de uma faixa é decodificado **uma vez por job** e o PCM é
//! compartilhado por todos os módulos (spec §13.2).

/// Erros de áudio.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("formato não suportado: {0}")]
    Unsupported(String),
}
