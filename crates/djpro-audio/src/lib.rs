//! Áudio: decodificação (symphonia) e geração de waveform (spec §10.7).
//!
//! Ainda por vir: reamostragem, codificação MP3 e reprodução de prévia.
//! Regra de desempenho: o áudio de uma faixa é decodificado **uma vez por job** e o PCM é
//! compartilhado por todos os módulos (spec §13.2).

mod decode;
pub mod mp3;
pub mod waveform;

pub use decode::{
    decode_interleaved, decode_interleaved_bytes, decode_mono, decode_mono_bytes,
    decode_mono_bytes_checked, decode_mono_checked,
};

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

/// Resultado da checagem de integridade de um arquivo de áudio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// Hash do áudio decodificado (spec §7.4); só calculado quando pedido e se a faixa tem
    /// duração suficiente.
    pub audio_hash: Option<String>,
    /// Pacotes que não decodificaram, mais 1 se o arquivo termina antes da duração declarada.
    /// `0` = íntegro.
    pub problems: u64,
}

impl Verified {
    #[must_use]
    pub fn is_intact(&self) -> bool {
        self.problems == 0
    }
}

/// Decodifica o arquivo inteiro **uma vez** e diz se está íntegro (sem pacotes ruins nem
/// truncamento). Com `want_hash`, calcula junto o hash do áudio (o mesmo de [`signature_of_file`]).
///
/// # Errors
/// Arquivo ilegível, formato não suportado ou sem áudio.
pub fn verify_file(path: &std::path::Path, want_hash: bool) -> Result<Verified> {
    verify_with(want_hash, |sink| decode_mono_checked(path, sink))
}

/// Como [`verify_file`], com o arquivo já lido para a memória.
///
/// # Errors
/// Formato não suportado ou sem áudio.
pub fn verify_bytes(bytes: Vec<u8>, extension: Option<&str>, want_hash: bool) -> Result<Verified> {
    verify_with(want_hash, |sink| {
        decode_mono_bytes_checked(bytes, extension, sink)
    })
}

fn verify_with(
    want_hash: bool,
    decode: impl FnOnce(&mut dyn FnMut(&[f32], u32)) -> Result<(u32, u64)>,
) -> Result<Verified> {
    use djpro_analysis::signature::SignatureBuilder;
    let mut builder: Option<SignatureBuilder> = None;
    let mut frames = 0_usize;
    let (_, problems) = decode(&mut |block, rate| {
        frames += block.len();
        if want_hash {
            if builder.is_none() {
                builder = SignatureBuilder::new(rate).ok();
            }
            if let Some(b) = builder.as_mut() {
                b.push(block);
            }
        }
    })?;
    if frames == 0 {
        return Err(Error::Decode("faixa sem áudio".into()));
    }
    Ok(Verified {
        audio_hash: builder.and_then(|b| b.finish().ok()).map(|s| s.audio_hash),
        problems,
    })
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
    analyze_with(|sink| decode_mono(path, sink))
}

/// Como [`analyze_file`], mas com o arquivo já lido para a memória (`extension` é a dica do
/// formato). Permite ler o disco em sequência e analisar sem voltar a ele (spec §13.2).
///
/// # Errors
/// Formato não suportado ou faixa com menos de 3 s.
pub fn analyze_bytes(bytes: Vec<u8>, extension: Option<&str>) -> Result<AudioAnalysis> {
    analyze_with(|sink| decode_mono_bytes(bytes, extension, sink))
}

fn analyze_with(
    decode: impl FnOnce(&mut dyn FnMut(&[f32], u32)) -> Result<u32>,
) -> Result<AudioAnalysis> {
    use djpro_analysis::{signature::SignatureBuilder, timbre::TimbreBuilder};
    let mut builders: Option<(SignatureBuilder, Option<TimbreBuilder>)> = None;
    let mut failure = None;
    decode(&mut |block, rate| {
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

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
mod tests {
    use super::*;

    /// WAV estéreo de 5 s com duas notas, em PCM de 16 bits.
    fn wav_bytes() -> Vec<u8> {
        let (rate, channels, seconds) = (44_100_u32, 2_u16, 5_u32);
        let mut data = Vec::new();
        for i in 0..rate * seconds {
            let t = i as f32 / rate as f32;
            for c in 0..channels {
                let hz = if t < 2.5 { 440.0 } else { 660.0 } * (1.0 + f32::from(c) * 0.5);
                let v = ((std::f32::consts::TAU * hz * t).sin() * 0.5 * 32767.0) as i16;
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
        w.extend_from_slice(&(2 * channels).to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        w
    }

    #[test]
    fn analysis_from_memory_equals_analysis_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        let bytes = wav_bytes();
        std::fs::write(&path, &bytes).unwrap();

        let from_disk = analyze_file(&path).unwrap();
        let from_memory = analyze_bytes(bytes, Some("wav")).unwrap();
        assert_eq!(from_disk.signature, from_memory.signature);
        assert_eq!(from_disk.timbre, from_memory.timbre);
    }

    #[test]
    fn verify_accepts_a_whole_file_and_flags_a_truncated_one() {
        let wav = wav_bytes();
        let ok = verify_bytes(wav.clone(), Some("wav"), true).unwrap();
        assert!(ok.is_intact());
        // O hash do áudio é o mesmo da assinatura.
        let sig = analyze_bytes(wav.clone(), Some("wav")).unwrap().signature;
        assert_eq!(ok.audio_hash.as_deref(), Some(sig.audio_hash.as_str()));

        // Cortado ao meio: o cabeçalho ainda promete 5 s.
        let cut = wav[..wav.len() / 2].to_vec();
        let bad = verify_bytes(cut, Some("wav"), false).unwrap();
        assert!(
            !bad.is_intact(),
            "arquivo truncado não pode passar: {bad:?}"
        );
        assert!(bad.audio_hash.is_none(), "sem hash quando não foi pedido");
    }

    #[test]
    fn verify_fails_on_garbage() {
        assert!(verify_bytes(vec![7; 4096], Some("mp3"), true).is_err());
    }

    #[test]
    fn garbage_in_memory_is_an_error_not_a_panic() {
        assert!(analyze_bytes(vec![1, 2, 3, 4], Some("mp3")).is_err());
    }
}
