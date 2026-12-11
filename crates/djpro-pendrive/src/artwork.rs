//! Capas do pendrive (issue #86, spec §14.2.8): as duas miniaturas que o aparelho lê.
//!
//! Cada capa vira dois JPEG quadrados em `PIONEER/Artwork/NNNNN/`: `aN.jpg` (80×80, lista) e
//! `aN_m.jpg` (240×240, tela de detalhe). Os bancos apontam só para o `aN.jpg`; o aparelho acha
//! o `_m` pelo nome. A imagem de entrada é tratada como bytes e nunca guardada inteira: só as
//! duas miniaturas ficam em memória, então milhares de faixas não estouram a RAM.
//!
//! O tamanho das pastas (100 capas cada) e a qualidade do JPEG seguem o que se sabe de
//! exportações do Rekordbox, mas **não foram validados em aparelho** (teste de 14/12).

use std::io::Cursor;

use image::{DynamicImage, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType};
use sha2::{Digest, Sha256};

/// Lado da capa pequena (lista do aparelho).
pub const SMALL_SIZE: u32 = 80;
/// Lado da capa média (detalhe da faixa).
pub const MEDIUM_SIZE: u32 = 240;
/// Teto do lado da imagem de entrada: acima disso ela é recusada em vez de decodificada
/// (um PNG de 20 000 px ocuparia gigabytes). Capas de 800×800 são o comum; margem de sobra.
pub const MAX_INPUT_SIDE: u32 = 4096;
/// Maior arquivo de capa aceito como entrada.
const MAX_INPUT_BYTES: usize = 32 * 1024 * 1024;
/// Capas por pasta `NNNNN`.
pub const PER_FOLDER: u32 = 100;
const QUALITY: u8 = 85;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ArtworkError {
    #[error("imagem inválida: {0}")]
    Invalid(String),
    #[error("imagem grande demais ({0} px de lado)")]
    TooLarge(u32),
}

/// As duas versões de uma capa, prontas para gravar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkImages {
    /// SHA-256 dos bytes de entrada: duas faixas do mesmo álbum com a mesma imagem dividem a capa.
    pub hash: [u8; 32],
    /// JPEG 80×80.
    pub small: Vec<u8>,
    /// JPEG 240×240.
    pub medium: Vec<u8>,
}

fn invalid(e: impl std::fmt::Display) -> ArtworkError {
    ArtworkError::Invalid(e.to_string())
}

fn jpeg(img: &DynamicImage) -> Result<Vec<u8>, ArtworkError> {
    let mut out = Vec::new();
    // JPEG baseline em RGB (sem alfa), o que qualquer aparelho decodifica.
    JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode_image(&DynamicImage::ImageRgb8(img.to_rgb8()))
        .map_err(invalid)?;
    Ok(out)
}

/// Gera as miniaturas 80×80 e 240×240 (corta o centro para ficar quadrada) de uma imagem
/// JPEG, PNG ou WebP.
///
/// # Errors
/// Imagem ilegível, de formato sem suporte ou grande demais.
pub fn render(source: &[u8]) -> Result<ArtworkImages, ArtworkError> {
    if source.len() > MAX_INPUT_BYTES {
        return Err(ArtworkError::Invalid("arquivo grande demais".into()));
    }
    let reader = ImageReader::new(Cursor::new(source))
        .with_guessed_format()
        .map_err(invalid)?;
    let (w, h) = reader.into_dimensions().map_err(invalid)?;
    if w.max(h) > MAX_INPUT_SIDE {
        return Err(ArtworkError::TooLarge(w.max(h)));
    }
    if w == 0 || h == 0 {
        return Err(ArtworkError::Invalid("imagem vazia".into()));
    }
    let img = image::load_from_memory(source).map_err(invalid)?;
    let side = img.width().min(img.height());
    let square = img.crop_imm(
        (img.width() - side) / 2,
        (img.height() - side) / 2,
        side,
        side,
    );
    let small = square.resize_exact(SMALL_SIZE, SMALL_SIZE, FilterType::Lanczos3);
    let medium = square.resize_exact(MEDIUM_SIZE, MEDIUM_SIZE, FilterType::Lanczos3);
    Ok(ArtworkImages {
        hash: Sha256::digest(source).into(),
        small: jpeg(&small)?,
        medium: jpeg(&medium)?,
    })
}

/// Caminho (com barra inicial) da capa pequena de número `n` (começa em 1), como os bancos o
/// guardam: `/PIONEER/Artwork/00001/a1.jpg`.
#[must_use]
pub fn small_path(n: u32) -> String {
    let folder = (n.saturating_sub(1)) / PER_FOLDER + 1;
    format!("/PIONEER/Artwork/{folder:05}/a{n}.jpg")
}

/// Caminho da capa média que acompanha a pequena (`a1.jpg` → `a1_m.jpg`).
#[must_use]
pub fn medium_path(small: &str) -> String {
    small.replace(".jpg", "_m.jpg")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x % 251) as u8, (y % 251) as u8, 7])
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn dims(jpg: &[u8]) -> (u32, u32) {
        let img = image::load_from_memory_with_format(jpg, image::ImageFormat::Jpeg).unwrap();
        (img.width(), img.height())
    }

    #[test]
    fn gera_80_e_240_quadradas_mesmo_de_imagem_retangular() {
        let a = render(&png(300, 200)).unwrap();
        assert_eq!(dims(&a.small), (80, 80));
        assert_eq!(dims(&a.medium), (240, 240));
        assert_eq!(&a.small[..2], &[0xff, 0xd8]);
    }

    #[test]
    fn imagem_pequena_tambem_sai_em_tamanho_fixo() {
        let a = render(&png(40, 40)).unwrap();
        assert_eq!(dims(&a.medium), (240, 240));
    }

    #[test]
    fn mesma_imagem_mesmo_hash_e_imagem_diferente_outro() {
        let (x, y) = (png(100, 100), png(101, 100));
        assert_eq!(render(&x).unwrap().hash, render(&x).unwrap().hash);
        assert_ne!(render(&x).unwrap().hash, render(&y).unwrap().hash);
    }

    #[test]
    fn recusa_lixo_e_imagem_gigante() {
        assert!(matches!(
            render(b"nao sou imagem"),
            Err(ArtworkError::Invalid(_))
        ));
        assert_eq!(
            render(&png(MAX_INPUT_SIDE + 1, 1)),
            Err(ArtworkError::TooLarge(MAX_INPUT_SIDE + 1))
        );
    }

    #[test]
    fn caminhos_trocam_de_pasta_a_cada_cem() {
        assert_eq!(small_path(1), "/PIONEER/Artwork/00001/a1.jpg");
        assert_eq!(small_path(100), "/PIONEER/Artwork/00001/a100.jpg");
        assert_eq!(small_path(101), "/PIONEER/Artwork/00002/a101.jpg");
        assert_eq!(
            medium_path("/PIONEER/Artwork/00001/a1.jpg"),
            "/PIONEER/Artwork/00001/a1_m.jpg"
        );
    }
}
