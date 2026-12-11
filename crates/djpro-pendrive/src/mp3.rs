//! Contagem de quadros de um MP3, para a tabela `PVBR` do ANLZ.
//!
//! Nos arquivos reais, a tabela de um MP3 de taxa constante tem zeros e, na última palavra, o
//! total de amostras (quadros × 1152, sem contar o quadro `Info`/`Xing` do codificador).
//! Para arquivos que não são MP3 (FLAC, WAV…) a tabela inteira é zero. Para MP3 de taxa variável
//! o Rekordbox guarda posições de busca; o formato dessas posições ainda não foi decifrado.

/// O que a leitura dos cabeçalhos de quadro encontrou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mp3Info {
    /// Quadros de áudio (sem o quadro de informações do codificador).
    pub frames: u32,
    /// Amostras por quadro: 1152 (MPEG-1) ou 576 (MPEG-2/2.5).
    pub samples_per_frame: u32,
    /// Há um quadro `Xing` (taxa variável).
    pub variable_bitrate: bool,
    /// Os quadros não têm todos a mesma taxa de bits.
    pub bitrate_changes: bool,
}

impl Mp3Info {
    /// Total de amostras por canal (`quadros × amostras por quadro`).
    #[must_use]
    pub fn total_samples(&self) -> u32 {
        self.frames.saturating_mul(self.samples_per_frame)
    }
}

const BITRATES_V1_L3: [u32; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];
const BITRATES_V2_L3: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
const RATES: [[u32; 3]; 3] = [
    [44100, 48000, 32000],
    [22050, 24000, 16000],
    [11025, 12000, 8000],
];

struct Header {
    len: usize,
    samples: u32,
    bitrate: u32,
    mono: bool,
    mpeg1: bool,
}

fn header(b: &[u8]) -> Option<Header> {
    if b.len() < 4 || b[0] != 0xff || b[1] & 0xe0 != 0xe0 {
        return None;
    }
    let version = (b[1] >> 3) & 3; // 3 = MPEG-1, 2 = MPEG-2, 0 = MPEG-2.5
    let layer = (b[1] >> 1) & 3; // 1 = camada III
    if version == 1 || layer != 1 {
        return None;
    }
    let (bitrate_idx, rate_idx) = (usize::from(b[2] >> 4), usize::from((b[2] >> 2) & 3));
    if bitrate_idx == 0 || bitrate_idx == 15 || rate_idx == 3 {
        return None;
    }
    let mpeg1 = version == 3;
    let bitrate = if mpeg1 {
        BITRATES_V1_L3[bitrate_idx]
    } else {
        BITRATES_V2_L3[bitrate_idx]
    };
    let rate = RATES[match version {
        3 => 0,
        2 => 1,
        _ => 2,
    }][rate_idx];
    let padding = usize::from((b[2] >> 1) & 1);
    let samples = if mpeg1 { 1152 } else { 576 };
    let len = (samples as usize / 8) * bitrate as usize * 1000 / rate as usize + padding;
    Some(Header {
        len,
        samples,
        bitrate,
        mono: (b[3] >> 6) == 3,
        mpeg1,
    })
}

/// Percorre os quadros de um MP3 inteiro (pula a etiqueta `ID3v2` do começo).
#[must_use]
pub fn scan(bytes: &[u8]) -> Option<Mp3Info> {
    walk(bytes, None)
}

/// Posição (em bytes, desde o começo do arquivo) de cada quadro de áudio, sem o quadro de
/// informações do codificador. É o que falta para montar a tabela de busca de [`crate::vbr`].
#[must_use]
pub fn frame_offsets(bytes: &[u8]) -> Option<Vec<u32>> {
    let mut offsets = Vec::new();
    walk(bytes, Some(&mut offsets))?;
    Some(offsets)
}

fn walk(bytes: &[u8], mut offsets: Option<&mut Vec<u32>>) -> Option<Mp3Info> {
    let mut at = 0;
    if bytes.len() >= 10 && &bytes[..3] == b"ID3" {
        let size = bytes[6..10]
            .iter()
            .fold(0_usize, |acc, b| (acc << 7) | usize::from(b & 0x7f));
        at = 10 + size;
    }
    // Procura o primeiro quadro (pode haver lixo depois da etiqueta).
    while at + 4 <= bytes.len() && header(&bytes[at..]).is_none() {
        at += 1;
        if at > 1 << 20 {
            return None;
        }
    }
    let (mut frames, mut samples_per_frame, mut first_bitrate) = (0_u32, 0_u32, 0_u32);
    let (mut variable_bitrate, mut bitrate_changes) = (false, false);
    let mut first = true;
    while let Some(h) = bytes.get(at..).and_then(header) {
        if at + h.len > bytes.len() {
            break;
        }
        if first {
            first = false;
            samples_per_frame = h.samples;
            first_bitrate = h.bitrate;
            // O quadro de informações do codificador traz `Xing`/`Info` depois da informação lateral.
            let side = match (h.mpeg1, h.mono) {
                (true, false) => 32,
                (true, true) | (false, false) => 17,
                (false, true) => 9,
            };
            let tag = bytes.get(at + 4 + side..at + 8 + side);
            if matches!(tag, Some(b"Xing" | b"Info")) {
                variable_bitrate = tag == Some(b"Xing");
                at += h.len;
                continue;
            }
        }
        if h.bitrate != first_bitrate {
            bitrate_changes = true;
        }
        if let Some(list) = offsets.as_deref_mut() {
            list.push(u32::try_from(at).ok()?);
        }
        frames += 1;
        at += h.len;
    }
    (frames > 0).then_some(Mp3Info {
        frames,
        samples_per_frame,
        variable_bitrate,
        bitrate_changes,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Quadro MPEG-1 camada III, 128 kbps, 44,1 kHz, estéreo, sem padding: 417 bytes.
    fn frame() -> Vec<u8> {
        let mut f = vec![0xff, 0xfb, 0x90, 0x00];
        f.resize(417, 0);
        f
    }

    #[test]
    fn conta_quadros_e_amostras() {
        let bytes: Vec<u8> = (0..10).flat_map(|_| frame()).collect();
        let info = scan(&bytes).unwrap();
        assert_eq!(info.frames, 10);
        assert_eq!(info.total_samples(), 11520);
        assert!(!info.variable_bitrate && !info.bitrate_changes);
    }

    #[test]
    fn pula_etiqueta_id3_e_quadro_de_informacoes() {
        let mut bytes = b"ID3\x03\x00\x00\x00\x00\x00\x05abcde".to_vec();
        let mut info_frame = frame();
        info_frame[36..40].copy_from_slice(b"Info");
        bytes.extend(info_frame);
        bytes.extend((0..3).flat_map(|_| frame()));
        let info = scan(&bytes).unwrap();
        assert_eq!(info.frames, 3);
    }

    #[test]
    fn posicao_de_cada_quadro() {
        let mut bytes = b"ID3\x03\x00\x00\x00\x00\x00\x05abcde".to_vec();
        bytes.extend((0..3).flat_map(|_| frame()));
        assert_eq!(frame_offsets(&bytes).unwrap(), [15, 15 + 417, 15 + 834]);
    }

    #[test]
    fn nao_mp3_nao_tem_quadros() {
        assert_eq!(scan(b"RIFF....WAVEfmt "), None);
        assert_eq!(scan(&[]), None);
    }
}
