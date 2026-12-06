//! Texto `DeviceSQL`.
//!
//! Três formas dividem o mesmo campo, distinguidas pelo primeiro byte:
//!
//! | primeiro byte | forma | conteúdo |
//! |---|---|---|
//! | ímpar (`!= 0x40`, `!= 0x90`… ver abaixo) | ASCII curto | `(len + 1) * 2 + 1`, depois o texto |
//! | `0x40` | ASCII longo | `u16` tamanho (conta os 4 bytes de cabeçalho), 1 byte de enchimento, texto |
//! | `0x90` | UTF-16LE longo | idem, o texto em unidades de 16 bits, **sem terminador** |
//!
//! O byte de tamanho curto é "incrementado, dobrado e incrementado de novo", por isso um `len`
//! simples sai como lixo. ASCII curto vai até 125 bytes; acima disso, ASCII longo.
//! Strings longas começam em múltiplo de 4 dentro da linha (o enchimento é de zeros).

/// Maior texto ASCII que cabe na forma curta.
const SHORT_MAX: usize = 0x7d;

/// Codifica na forma que o Rekordbox escolheria: ASCII curto, ASCII longo ou UTF-16.
#[must_use]
pub fn encode(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        if text.len() <= SHORT_MAX {
            short_ascii(text)
        } else {
            long(0x40, text.as_bytes())
        }
    } else {
        let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        long(0x90, &units)
    }
}

fn short_ascii(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 1);
    // `text.len() <= SHORT_MAX`, então cabe em um byte.
    out.push(u8::try_from((text.len() + 1) * 2 + 1).unwrap_or(0xff));
    out.extend_from_slice(text.as_bytes());
    out
}

fn long(flag: u8, body: &[u8]) -> Vec<u8> {
    let len = 4 + body.len();
    let mut out = Vec::with_capacity(len);
    out.push(flag);
    out.extend_from_slice(&u16::try_from(len).unwrap_or(u16::MAX).to_le_bytes());
    out.push(0);
    out.extend_from_slice(body);
    out
}

/// Acrescenta `text` à linha e devolve o deslocamento onde começou. Strings longas começam em
/// múltiplo de 4 (enchimento de zeros).
pub fn push(row: &mut Vec<u8>, text: &str) -> usize {
    let encoded = encode(text);
    if matches!(encoded.first(), Some(0x40 | 0x90)) {
        while !row.len().is_multiple_of(4) {
            row.push(0);
        }
    }
    let at = row.len();
    row.extend_from_slice(&encoded);
    at
}

/// Tamanho, em bytes, da string que começa em `at` (cabeçalho incluído). `None` se o cabeçalho
/// não for de string ou ela passar do fim de `bytes`.
#[must_use]
pub fn encoded_len(bytes: &[u8], at: usize) -> Option<usize> {
    let first = *bytes.get(at)?;
    let len = match first {
        0x40 | 0x90 => {
            let raw = bytes.get(at + 1..at + 3)?;
            usize::from(u16::from_le_bytes([raw[0], raw[1]]))
        }
        n if n % 2 == 1 => usize::from(n.saturating_sub(1) / 2),
        _ => return None,
    };
    (len > 0 && at + len <= bytes.len()).then_some(len)
}

/// Lê a string que começa em `at`. Texto inválido vira vazio em vez de erro: um nome estranho
/// numa linha não deve impedir a leitura do resto.
#[must_use]
pub fn decode(bytes: &[u8], at: usize) -> String {
    let Some(len) = encoded_len(bytes, at) else {
        return String::new();
    };
    match bytes[at] {
        0x40 => String::from_utf8_lossy(&bytes[at + 4..at + len]).into_owned(),
        0x90 => {
            let units: Vec<u16> = bytes[at + 4..at + len]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                // Exports antigos terminavam em NUL (contado no tamanho).
                .take_while(|&u| u != 0)
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(&bytes[at + 1..at + len]).into_owned(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ascii_curto_usa_o_tamanho_dobrado() {
        // "Red" → (3 + 1) * 2 + 1 = 9 (exemplo real de `colors`).
        assert_eq!(encode("Red"), [0x09, b'R', b'e', b'd']);
        assert_eq!(decode(&encode("Red"), 0), "Red");
        assert_eq!(encode(""), [0x03]);
        assert_eq!(decode(&[0x03], 0), "");
    }

    #[test]
    fn utf16_sem_terminador_como_o_rekordbox() {
        // Artista real "LÜRUM": `90 0e 00 00 4c 00 dc 00 52 00 55 00 4d 00`.
        let esperado = [
            0x90, 0x0e, 0x00, 0x00, 0x4c, 0x00, 0xdc, 0x00, 0x52, 0x00, 0x55, 0x00, 0x4d, 0x00,
        ];
        assert_eq!(encode("LÜRUM"), esperado);
        assert_eq!(decode(&esperado, 0), "LÜRUM");
    }

    #[test]
    fn ascii_longo_a_partir_de_126_bytes() {
        let texto = "a".repeat(126);
        let e = encode(&texto);
        assert_eq!(&e[..4], [0x40, 130, 0, 0]);
        assert_eq!(decode(&e, 0), texto);
        let curto = "a".repeat(125);
        assert_eq!(encode(&curto).len(), 126);
        assert_eq!(decode(&encode(&curto), 0), curto);
    }

    #[test]
    fn string_longa_alinha_em_multiplo_de_quatro() {
        let mut linha = vec![0; 10];
        let at = push(&mut linha, "Café");
        assert_eq!(at, 12);
        assert_eq!(&linha[10..12], [0, 0]);
        assert_eq!(decode(&linha, at), "Café");
        let at = push(&mut linha, "ok");
        assert_eq!(at, linha.len() - 3);
    }

    #[test]
    fn cabecalho_invalido_ou_truncado_vira_vazio() {
        assert_eq!(decode(&[0x02, b'a'], 0), "");
        assert_eq!(decode(&[0x09, b'R'], 0), "");
        assert_eq!(encoded_len(&[], 0), None);
    }
}
