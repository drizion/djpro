//! A senha do `exportLibrary.db`.
//!
//! Ao contrário do `master.db`, cuja chave é embrulhada por instalação, esta é a **mesma em todo
//! pendrive** — tem de ser, senão nenhum outro computador (ou aparelho) leria o export. O
//! Rekordbox a carrega ofuscada: decodifica-se base85 (alfabeto RFC 1924), aplica-se XOR com uma
//! chave curta repetida e descomprime-se com zlib.
//!
//! O blob e a chave de XOR são os documentados pelo `pyrekordbox`; a senha derivada é conferida
//! contra o prefixo conhecido (`r8gd`), então uma constante errada falha aqui e não como um
//! banco ilegível mais tarde.

use std::io::Read;

use flate2::read::ZlibDecoder;

/// A senha ofuscada, como o Rekordbox a guarda.
const BLOB: &str =
    "PN_1dH8$oLJY)16j_RvM6qphWw`476>;C1cWmI#se(PG`j}~xAjlufj?`#0i{;=glh(SkW)y0>n?YEiD`l%t(";

/// Chave de XOR, repetida byte a byte sobre o blob decodificado.
const XOR_KEY: &[u8] = b"657f48f84c437cc1";

/// Alfabeto base85 da RFC 1924 (não é o do Ascii85).
const ALPHABET: &[u8; 85] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";

/// Toda senha derivada começa assim.
const EXPECTED_PREFIX: &str = "r8gd";

/// Erros ao derivar a senha.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum KeyError {
    #[error("caractere {0:?} fora do alfabeto base85")]
    Alphabet(char),
    #[error("o blob desofuscado não é zlib: {0}")]
    Inflate(String),
    #[error("a senha derivada não é texto UTF-8")]
    NotText,
    #[error("a senha derivada não começa com {EXPECTED_PREFIX:?}: alguma constante está errada")]
    WrongPrefix,
}

/// Deriva a senha do `exportLibrary.db`.
///
/// # Errors
///
/// Só se as constantes embutidas estiverem corrompidas.
pub fn passphrase() -> Result<String, KeyError> {
    let decoded = base85_decode(BLOB)?;
    let xored: Vec<u8> = decoded
        .iter()
        .zip(XOR_KEY.iter().cycle())
        .map(|(b, k)| b ^ k)
        .collect();
    let mut inflated = Vec::new();
    ZlibDecoder::new(xored.as_slice())
        .read_to_end(&mut inflated)
        .map_err(|e| KeyError::Inflate(e.to_string()))?;
    let key = String::from_utf8(inflated).map_err(|_| KeyError::NotText)?;
    if key.starts_with(EXPECTED_PREFIX) {
        Ok(key)
    } else {
        Err(KeyError::WrongPrefix)
    }
}

/// Base85 RFC 1924: cinco caracteres são quatro bytes; um grupo final curto traz um byte a menos
/// que o tamanho dele.
fn base85_decode(text: &str) -> Result<Vec<u8>, KeyError> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::with_capacity(chars.len() * 4 / 5 + 4);
    for group in chars.chunks(5) {
        let mut value: u64 = 0;
        for &c in group {
            let digit = ALPHABET
                .iter()
                .position(|&a| char::from(a) == c)
                .ok_or(KeyError::Alphabet(c))?;
            value = value * 85 + u64::try_from(digit).unwrap_or(0);
        }
        let bytes = u32::try_from(value & 0xffff_ffff)
            .unwrap_or(0)
            .to_be_bytes();
        let take = if group.len() == 5 { 4 } else { group.len() - 1 };
        out.extend_from_slice(&bytes[..take]);
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn deriva_a_senha_conhecida() {
        let senha = passphrase().unwrap();
        assert!(senha.starts_with("r8gd"));
        assert!(senha.is_ascii());
    }

    #[test]
    fn alfabeto_invalido_e_recusado() {
        assert_eq!(
            base85_decode("abc\u{e9}d"),
            Err(KeyError::Alphabet('\u{e9}'))
        );
    }
}
