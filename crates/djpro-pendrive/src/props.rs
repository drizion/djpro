//! Profundidade em bits e bitrate de uma faixa, como o Rekordbox os grava nos bancos.
//!
//! Regras (issue #82, spec §14.2.8):
//! - **Profundidade**: a do arquivo em formatos sem perda (WAV, AIFF, FLAC, ALAC). Em formatos
//!   com perda (MP3, AAC, OGG) o Rekordbox grava 16, a precisão do áudio decodificado.
//! - **Bitrate** (kbps): em lossy, o do arquivo. Em WAV/AIFF é o fluxo PCM
//!   (`taxa × bits × canais`, ex.: 1411 em 44,1 kHz/16 bits/estéreo). Em FLAC/ALAC é a média do
//!   arquivo (`tamanho × 8 ÷ duração`).
//!
//! Os valores ainda não foram conferidos contra uma exportação real do Rekordbox; a conferência
//! está prevista no teste em aparelhos da semana de 2026-12-14.

/// O que se sabe de uma faixa para calcular os dois valores.
#[derive(Debug, Clone, Copy, Default)]
pub struct TrackAudio<'a> {
    /// Extensão em minúsculas, sem ponto (`wav`, `flac`, `mp3`…).
    pub format: &'a str,
    /// Bitrate lido do arquivo, em kbps.
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    /// Bits por amostra, quando o formato declara.
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub file_size: u64,
    pub duration_ms: u64,
}

/// `true` para formatos sem perda.
#[must_use]
pub fn is_lossless(format: &str) -> bool {
    matches!(format, "wav" | "aif" | "aiff" | "flac" | "alac")
}

/// Profundidade em bits para o banco (`0` só se um formato sem perda não a declara).
#[must_use]
pub fn sample_depth(t: &TrackAudio) -> u16 {
    if is_lossless(t.format) {
        t.bit_depth.map_or(0, u16::from)
    } else {
        16
    }
}

/// Bitrate em kbps para o banco (`0` se não dá para saber).
#[must_use]
pub fn bitrate_kbps(t: &TrackAudio) -> u32 {
    if !is_lossless(t.format) {
        return t.bitrate.unwrap_or(0);
    }
    let pcm = matches!(t.format, "wav" | "aif" | "aiff");
    if pcm && let (Some(rate), Some(depth), Some(ch)) = (t.sample_rate, t.bit_depth, t.channels) {
        return rate * u32::from(depth) * u32::from(ch) / 1000;
    }
    if t.duration_ms > 0 && t.file_size > 0 {
        // bits ÷ milissegundos = kbps
        let kbps = t.file_size.saturating_mul(8) / t.duration_ms;
        return u32::try_from(kbps).unwrap_or(u32::MAX);
    }
    t.bitrate.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(depth: u8) -> TrackAudio<'static> {
        TrackAudio {
            format: "wav",
            sample_rate: Some(44_100),
            bit_depth: Some(depth),
            channels: Some(2),
            file_size: 1,
            duration_ms: 1000,
            ..TrackAudio::default()
        }
    }

    #[test]
    fn wav_16_e_24_bits() {
        assert_eq!(sample_depth(&wav(16)), 16);
        assert_eq!(bitrate_kbps(&wav(16)), 1411);
        assert_eq!(sample_depth(&wav(24)), 24);
        assert_eq!(bitrate_kbps(&wav(24)), 2116);
    }

    #[test]
    fn flac_usa_media_do_arquivo() {
        let t = TrackAudio {
            format: "flac",
            sample_rate: Some(44_100),
            bit_depth: Some(24),
            channels: Some(2),
            // 30 s a 900 kbps
            file_size: 900 * 1000 / 8 * 30,
            duration_ms: 30_000,
            ..TrackAudio::default()
        };
        assert_eq!(sample_depth(&t), 24);
        assert_eq!(bitrate_kbps(&t), 900);
    }

    #[test]
    fn lossy_grava_16_e_o_bitrate_do_arquivo() {
        let t = TrackAudio {
            format: "mp3",
            bitrate: Some(320),
            ..TrackAudio::default()
        };
        assert_eq!(sample_depth(&t), 16);
        assert_eq!(bitrate_kbps(&t), 320);
    }

    #[test]
    fn sem_dados_nao_inventa() {
        let t = TrackAudio {
            format: "flac",
            ..TrackAudio::default()
        };
        assert_eq!(sample_depth(&t), 0);
        assert_eq!(bitrate_kbps(&t), 0);
    }
}
