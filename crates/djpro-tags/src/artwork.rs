//! Capa (spec §10.5): ler a imagem embutida, validar imagens novas, gerar a miniatura do cache
//! e a versão normalizada para CDJ/XDJ (JPEG baseline, quadrada, até 800 px).
//!
//! As imagens são tratadas como bytes opacos: o banco guarda só o hash e as dimensões, e os
//! arquivos ficam no cache da área de trabalho (`djpro_db::artwork`).

use std::{io::Cursor, path::Path};

use image::{
    DynamicImage, ImageFormat, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType,
};
use lofty::{
    file::TaggedFileExt,
    picture::{MimeType, Picture, PictureType},
    tag::Tag,
};

use crate::{Error, preferred_type};

/// Lado da miniatura guardada no cache (spec §7.1).
pub const THUMB_SIZE: u32 = 256;
/// Lado máximo da capa normalizada (spec §10.5, compatibilidade com CDJ/XDJ).
pub const NORMALIZED_MAX: u32 = 800;
/// Imagens maiores que isto são recusadas (evita estourar memória com arquivos estranhos).
const MAX_BYTES: usize = 32 * 1024 * 1024;

/// Uma imagem válida, já com tipo e dimensões.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInfo {
    /// `image/jpeg`, `image/png`, `image/webp`…
    pub mime: &'static str,
    /// Extensão do arquivo no cache (`jpg`, `png`, `webp`).
    pub ext: &'static str,
    pub width: u32,
    pub height: u32,
}

/// O que fazer com a capa ao gravar as tags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ArtworkWrite {
    /// Não mexe nas imagens do arquivo.
    #[default]
    Keep,
    /// Troca a capa (frente) por estes bytes.
    Set(Vec<u8>),
    /// Remove todas as imagens.
    Remove,
}

fn image_error(e: impl std::fmt::Display) -> Error {
    Error::Image(e.to_string())
}

/// Confere se os bytes são uma imagem suportada e lê tipo e dimensões (sem decodificar tudo).
///
/// # Errors
/// Formato desconhecido, sem suporte ou arquivo grande demais.
pub fn inspect(data: &[u8]) -> Result<ImageInfo, Error> {
    if data.len() > MAX_BYTES {
        return Err(Error::Image("imagem grande demais".into()));
    }
    let format = image::guess_format(data).map_err(image_error)?;
    let (mime, ext) = match format {
        ImageFormat::Jpeg => ("image/jpeg", "jpg"),
        ImageFormat::Png => ("image/png", "png"),
        ImageFormat::WebP => ("image/webp", "webp"),
        other => return Err(Error::Image(format!("formato sem suporte: {other:?}"))),
    };
    let (width, height) = ImageReader::with_format(Cursor::new(data), format)
        .into_dimensions()
        .map_err(image_error)?;
    Ok(ImageInfo {
        mime,
        ext,
        width,
        height,
    })
}

fn decode(data: &[u8]) -> Result<DynamicImage, Error> {
    inspect(data)?;
    image::load_from_memory(data).map_err(image_error)
}

fn jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    // JPEG não tem transparência: achata em RGB (fundo preto do canal alfa descartado).
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(&DynamicImage::ImageRgb8(img.to_rgb8()))
        .map_err(image_error)?;
    Ok(out)
}

/// Miniatura JPEG para o cache: o lado maior com [`THUMB_SIZE`] px, sem cortar.
///
/// # Errors
/// Imagem inválida.
pub fn thumbnail(data: &[u8]) -> Result<Vec<u8>, Error> {
    let img = decode(data)?;
    let small = if img.width().max(img.height()) > THUMB_SIZE {
        img.resize(THUMB_SIZE, THUMB_SIZE, FilterType::Triangle)
    } else {
        img
    };
    jpeg(&small, 85)
}

/// Capa normalizada (spec §10.5): JPEG baseline, quadrada (corta o centro) e com no máximo
/// [`NORMALIZED_MAX`] px de lado. Imagens menores não são ampliadas.
///
/// # Errors
/// Imagem inválida.
pub fn normalize(data: &[u8]) -> Result<Vec<u8>, Error> {
    let img = decode(data)?;
    let side = img.width().min(img.height());
    let x = (img.width() - side) / 2;
    let y = (img.height() - side) / 2;
    let square = img.crop_imm(x, y, side, side);
    let target = side.min(NORMALIZED_MAX);
    let resized = if target < side {
        square.resize_exact(target, target, FilterType::Lanczos3)
    } else {
        square
    };
    jpeg(&resized, 90)
}

/// A capa "principal" de uma tag: a frente, ou a primeira imagem se nenhuma tiver tipo.
fn front_index(tag: &Tag) -> Option<usize> {
    let pics = tag.pictures();
    pics.iter()
        .position(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| (!pics.is_empty()).then_some(0))
}

/// Bytes da capa embutida no arquivo, se houver.
///
/// # Errors
/// Arquivo ilegível.
pub fn embedded(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    let tagged = lofty::read_from_path(path).map_err(|source| Error::Read {
        path: path.display().to_string(),
        source,
    })?;
    let tag = tagged
        .tag(preferred_type(&tagged))
        .or_else(|| tagged.primary_tag())
        .or_else(|| tagged.first_tag());
    Ok(tag.and_then(|t| front_index(t).map(|i| t.pictures()[i].data().to_vec())))
}

fn mime_of(data: &[u8]) -> MimeType {
    match image::guess_format(data) {
        Ok(ImageFormat::Png) => MimeType::Png,
        Ok(ImageFormat::Jpeg) => MimeType::Jpeg,
        Ok(ImageFormat::Gif) => MimeType::Gif,
        Ok(ImageFormat::Bmp) => MimeType::Bmp,
        Ok(ImageFormat::Tiff) => MimeType::Tiff,
        Ok(ImageFormat::WebP) => MimeType::Unknown("image/webp".into()),
        _ => MimeType::Unknown("application/octet-stream".into()),
    }
}

/// Aplica a capa pedida na tag. Devolve `true` se algo mudou.
pub(crate) fn apply(tag: &mut Tag, w: &ArtworkWrite) -> bool {
    match w {
        ArtworkWrite::Keep => false,
        ArtworkWrite::Remove => {
            let had = !tag.pictures().is_empty();
            while !tag.pictures().is_empty() {
                tag.remove_picture(0);
            }
            had
        }
        ArtworkWrite::Set(data) => {
            let current = front_index(tag);
            if current.is_some_and(|i| tag.pictures()[i].data() == data.as_slice()) {
                return false;
            }
            if let Some(i) = current {
                tag.remove_picture(i);
            }
            tag.push_picture(
                Picture::unchecked(data.clone())
                    .pic_type(PictureType::CoverFront)
                    .mime_type(mime_of(data))
                    .build(),
            );
            true
        }
    }
}

/// PNG sintético para testes (aqui e nos outros crates).
#[doc(hidden)]
#[allow(clippy::cast_possible_truncation, clippy::missing_panics_doc)]
pub fn tests_png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([(x % 255) as u8, (y % 255) as u8, 90])
    });
    let mut out = Vec::new();
    #[allow(clippy::expect_used)]
    DynamicImage::ImageRgb8(img)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .expect("PNG em memória");
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        tests_png(w, h)
    }

    #[test]
    fn inspect_reads_type_and_size() {
        let info = inspect(&png(30, 20)).unwrap();
        assert_eq!(
            (info.mime, info.ext, info.width, info.height),
            ("image/png", "png", 30, 20)
        );
        assert!(inspect(b"isto nao e imagem").is_err());
    }

    #[test]
    fn thumbnail_keeps_aspect_and_limits_size() {
        let t = thumbnail(&png(1000, 500)).unwrap();
        let info = inspect(&t).unwrap();
        assert_eq!(
            (info.mime, info.width, info.height),
            ("image/jpeg", 256, 128)
        );
        // Pequena continua do mesmo tamanho.
        let info = inspect(&thumbnail(&png(100, 100)).unwrap()).unwrap();
        assert_eq!((info.width, info.height), (100, 100));
    }

    #[test]
    fn normalize_makes_square_jpeg_up_to_800() {
        let info = inspect(&normalize(&png(1600, 1200)).unwrap()).unwrap();
        assert_eq!(
            (info.mime, info.width, info.height),
            ("image/jpeg", 800, 800)
        );
        let info = inspect(&normalize(&png(300, 500)).unwrap()).unwrap();
        assert_eq!((info.width, info.height), (300, 300));
    }
}
