//! `SQLCipher` 4 com os parâmetros do `exportLibrary.db` (os mesmos do `master.db`), em memória.
//!
//! Recebe e devolve **bytes**: nada toca o disco. Formato:
//!
//! - páginas de 4096 bytes; os últimos 80 de cada uma são a "reserva": 16 de IV + 64 de HMAC;
//! - chave de cifra = PBKDF2-HMAC-SHA512(senha, sal = 16 primeiros bytes do arquivo, 256 000 voltas);
//! - chave do HMAC = PBKDF2-HMAC-SHA512(chave de cifra, sal ⊕ 0x3a, 2 voltas);
//! - AES-256-CBC sem preenchimento sobre `[0, 4016)` de cada página; na página 1 os 16 primeiros
//!   bytes (o sal) ficam de fora e o cabeçalho `SQLite format 3\0` é trocado pelo sal;
//! - HMAC-SHA512 sobre `texto cifrado + IV + número da página (u32 little-endian, base 1)`.

use aes::Aes256;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, block_padding::NoPadding};
use hmac::{Hmac, Mac};
use sha2::Sha512;

/// Tamanho da página.
pub const PAGE_SIZE: usize = 4096;
/// Bytes reservados no fim de cada página (IV + HMAC).
pub const RESERVE: usize = 80;
/// Parte cifrada da página (o que o SQLite enxerga como "usável").
const USABLE: usize = PAGE_SIZE - RESERVE;
const IV_LEN: usize = 16;
const HMAC_LEN: usize = 64;
/// Tamanho do sal.
pub const SALT_LEN: usize = 16;
const KDF_ITER: u32 = 256_000;
const HMAC_KDF_ITER: u32 = 2;
const HMAC_SALT_MASK: u8 = 0x3a;

/// Primeiros 16 bytes de todo arquivo SQLite sem criptografia.
pub const SQLITE_MAGIC: [u8; 16] = *b"SQLite format 3\0";

/// Erros de criptografia.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CipherError {
    #[error("o arquivo não tem páginas inteiras de {PAGE_SIZE} bytes ({0} bytes)")]
    NotWholePages(usize),
    #[error("senha errada (o HMAC da primeira página não confere)")]
    WrongKey,
    #[error("a imagem SQLite a cifrar é inválida: {0}")]
    BadPlainImage(&'static str),
    #[error("sem fonte de aleatoriedade: {0}")]
    Random(String),
}

/// As chaves derivadas (cifra e HMAC das páginas).
struct Keys {
    enc: [u8; 32],
    mac: [u8; 32],
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Nunca imprime material de chave.
        f.debug_struct("Keys").finish_non_exhaustive()
    }
}

impl Keys {
    fn derive(passphrase: &[u8], salt: &[u8; SALT_LEN]) -> Self {
        let mut enc = [0_u8; 32];
        pbkdf2::pbkdf2_hmac::<Sha512>(passphrase, salt, KDF_ITER, &mut enc);
        let mut mac_salt = *salt;
        for b in &mut mac_salt {
            *b ^= HMAC_SALT_MASK;
        }
        let mut mac = [0_u8; 32];
        pbkdf2::pbkdf2_hmac::<Sha512>(&enc, &mac_salt, HMAC_KDF_ITER, &mut mac);
        Self { enc, mac }
    }

    /// HMAC da página cifrada: `[início, USABLE + IV)` e o número da página.
    fn page_mac(&self, page: &[u8], page_no: u32) -> Hmac<Sha512> {
        let start = if page_no == 1 { SALT_LEN } else { 0 };
        // HMAC aceita chave de qualquer tamanho: `new_from_slice` nunca falha aqui.
        #[allow(clippy::expect_used)]
        let mut mac = Hmac::<Sha512>::new_from_slice(&self.mac)
            .expect("HMAC aceita chave de qualquer tamanho");
        mac.update(&page[start..USABLE + IV_LEN]);
        mac.update(&page_no.to_le_bytes());
        mac
    }
}

/// `true` se o arquivo parece um SQLite sem criptografia.
#[must_use]
pub fn is_plain_sqlite(bytes: &[u8]) -> bool {
    bytes.starts_with(&SQLITE_MAGIC)
}

/// Decifra o arquivo inteiro e devolve a imagem SQLite comum. Exige que o HMAC da página 1
/// confira — é assim que se sabe que a senha está certa. Devolve também quantas páginas tiveram
/// HMAC inválido (arquivo gravado pela metade ou corrompido).
///
/// # Errors
///
/// Se o tamanho não for de páginas inteiras ou a senha estiver errada.
pub fn decrypt_image(image: &[u8], passphrase: &[u8]) -> Result<(Vec<u8>, usize), CipherError> {
    if image.len() < PAGE_SIZE || !image.len().is_multiple_of(PAGE_SIZE) {
        return Err(CipherError::NotWholePages(image.len()));
    }
    let mut salt = [0_u8; SALT_LEN];
    salt.copy_from_slice(&image[..SALT_LEN]);
    let keys = Keys::derive(passphrase, &salt);
    if keys
        .page_mac(&image[..PAGE_SIZE], 1)
        .verify_slice(&image[USABLE + IV_LEN..PAGE_SIZE])
        .is_err()
    {
        return Err(CipherError::WrongKey);
    }
    let mut out = vec![0_u8; image.len()];
    let mut failures = 0;
    for (i, (dst, src)) in out
        .as_chunks_mut::<PAGE_SIZE>()
        .0
        .iter_mut()
        .zip(image.as_chunks::<PAGE_SIZE>().0)
        .enumerate()
    {
        if src.iter().all(|&b| b == 0) {
            continue; // página estendida e ainda vazia: o SQLCipher a mantém zerada
        }
        let page_no = u32::try_from(i + 1).unwrap_or(u32::MAX);
        if keys
            .page_mac(src, page_no)
            .verify_slice(&src[USABLE + IV_LEN..PAGE_SIZE])
            .is_err()
        {
            failures += 1;
        }
        let start = if i == 0 { SALT_LEN } else { 0 };
        dst.copy_from_slice(src);
        let decrypted =
            cbc::Decryptor::<Aes256>::new_from_slices(&keys.enc, &src[USABLE..USABLE + IV_LEN])
                .ok()
                .and_then(|c| {
                    c.decrypt_padded_mut::<NoPadding>(&mut dst[start..USABLE])
                        .ok()
                        .map(|_| ())
                });
        if decrypted.is_none() {
            failures += 1;
        }
        if i == 0 {
            dst[..SALT_LEN].copy_from_slice(&SQLITE_MAGIC);
        }
    }
    Ok((out, failures))
}

/// Cifra uma imagem SQLite comum (páginas de 4096 bytes e **reserva de 80 bytes** no cabeçalho,
/// byte 20 = 80) com a senha e o sal dados. `iv` preenche o IV de cada página; em produção ele
/// vem de [`random_iv`] (o `SQLCipher` também sorteia um IV novo a cada gravação).
///
/// # Errors
///
/// Se a imagem não tiver páginas inteiras, não for SQLite ou não reservar 80 bytes por página.
pub fn encrypt_image(
    plain: &[u8],
    passphrase: &[u8],
    salt: &[u8; SALT_LEN],
    mut iv: impl FnMut(&mut [u8; IV_LEN]) -> Result<(), CipherError>,
) -> Result<Vec<u8>, CipherError> {
    if plain.len() < PAGE_SIZE || !plain.len().is_multiple_of(PAGE_SIZE) {
        return Err(CipherError::NotWholePages(plain.len()));
    }
    if !is_plain_sqlite(plain) {
        return Err(CipherError::BadPlainImage("faltou o cabeçalho SQLite"));
    }
    if u16::from_be_bytes([plain[16], plain[17]]) != 4096 || plain[20] != 80 {
        return Err(CipherError::BadPlainImage(
            "o banco precisa ter páginas de 4096 bytes e reserva de 80",
        ));
    }
    let keys = Keys::derive(passphrase, salt);
    let mut out = vec![0_u8; plain.len()];
    for (i, (dst, src)) in out
        .as_chunks_mut::<PAGE_SIZE>()
        .0
        .iter_mut()
        .zip(plain.as_chunks::<PAGE_SIZE>().0)
        .enumerate()
    {
        if src.iter().all(|&b| b == 0) {
            continue;
        }
        let start = if i == 0 { SALT_LEN } else { 0 };
        let mut iv_bytes = [0_u8; IV_LEN];
        iv(&mut iv_bytes)?;
        dst[start..USABLE].copy_from_slice(&src[start..USABLE]);
        let len = USABLE - start;
        let cipher = cbc::Encryptor::<Aes256>::new_from_slices(&keys.enc, &iv_bytes)
            .map_err(|_| CipherError::BadPlainImage("chave ou IV inválidos"))?;
        cipher
            .encrypt_padded_mut::<NoPadding>(&mut dst[start..USABLE], len)
            .map_err(|_| CipherError::BadPlainImage("tamanho de bloco inválido"))?;
        if i == 0 {
            dst[..SALT_LEN].copy_from_slice(salt);
        }
        dst[USABLE..USABLE + IV_LEN].copy_from_slice(&iv_bytes);
        let page_no = u32::try_from(i + 1).unwrap_or(u32::MAX);
        let tag = keys.page_mac(dst, page_no).finalize().into_bytes();
        dst[USABLE + IV_LEN..USABLE + IV_LEN + HMAC_LEN].copy_from_slice(&tag);
    }
    Ok(out)
}

/// IV aleatório do sistema.
///
/// # Errors
///
/// Se o sistema não fornecer aleatoriedade.
pub fn random_iv(buf: &mut [u8; IV_LEN]) -> Result<(), CipherError> {
    getrandom::fill(buf).map_err(|e| CipherError::Random(e.to_string()))
}

/// Sal aleatório do sistema.
///
/// # Errors
///
/// Se o sistema não fornecer aleatoriedade.
pub fn random_salt() -> Result<[u8; SALT_LEN], CipherError> {
    let mut salt = [0_u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(|e| CipherError::Random(e.to_string()))?;
    Ok(salt)
}
