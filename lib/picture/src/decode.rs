use crate::{Bitmap, Pixel};
use derive_more::{Display, Error};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{FontdbResolver, ImageHrefResolver, Options, Resolvers, Tree},
};
use std::{io::Cursor, path::Path, sync::LazyLock};

/// How many pixels a picture may have. It takes four bytes for each.
const MOST_PIXELS: u64 = 50_000_000;

/// The fonts of the system. They are read when a drawing first has text.
static FONTS: LazyLock<FontdbResolver> = LazyLock::new(FontdbResolver::system);

/// How a file holds a picture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    /// As pixels.
    Pixels(ImageFormat),
    /// As an SVG drawing.
    Drawing,
}

#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
pub enum PictureError {
    #[display("The picture is too large to be shown: {width} x {height}.")]
    TooLarge { width: u32, height: u32 },
    #[display("The picture cannot be decoded: {_0}.")]
    Broken(#[error(not(source))] String),
}

impl Format {
    /// Guess it from the name of the file.
    #[must_use]
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?;
        if extension.eq_ignore_ascii_case("svg") {
            return Some(Self::Drawing);
        }
        let format = ImageFormat::from_extension(extension)?;
        format.reading_enabled().then_some(Self::Pixels(format))
    }
}

impl Bitmap {
    /// # Errors
    ///
    /// If the bytes are not a picture, or one that is too large.
    pub fn decode(bytes: &[u8], format: Format) -> Result<Self, PictureError> {
        match format {
            Format::Pixels(format) => decode_pixels(bytes, format),
            Format::Drawing => draw(bytes),
        }
    }
}

pub(crate) fn check_size(width: u32, height: u32) -> Result<(), PictureError> {
    let count = u64::from(width).saturating_mul(height.into());
    if count > MOST_PIXELS {
        return Err(PictureError::TooLarge { width, height });
    }
    Ok(())
}

fn broken(error: impl ToString) -> PictureError {
    PictureError::Broken(error.to_string())
}

fn decode_pixels(bytes: &[u8], format: ImageFormat) -> Result<Bitmap, PictureError> {
    // A file may have been given the extension of another format.
    let format = image::guess_format(bytes).unwrap_or(format);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(Limits::default());
    let mut decoder = reader.into_decoder().map_err(broken)?;
    let (width, height) = decoder.dimensions();
    check_size(width, height)?;
    let orientation = decoder.orientation().map_err(broken)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(broken)?;
    picture.apply_orientation(orientation);
    let picture = picture.into_rgba8();
    let (pixels, _) = picture.as_chunks();
    let pixels = pixels.iter().copied().map(premultiply);
    Ok(Bitmap::new(
        picture.width(),
        picture.height(),
        pixels.collect(),
    ))
}

fn premultiply([red, green, blue, alpha]: Pixel) -> Pixel {
    let multiply = |colour: u8| {
        let product = u16::from(colour).saturating_mul(alpha.into());
        u8::try_from(product.saturating_add(127) / 255).unwrap_or(u8::MAX)
    };
    [multiply(red), multiply(green), multiply(blue), alpha]
}

fn draw(bytes: &[u8]) -> Result<Bitmap, PictureError> {
    let resolvers = Resolvers {
        image_href: ImageHrefResolver {
            // Another file is none of the business of a picture that anyone may have made.
            resolve_string: Box::new(|_, _, _| None),
            ..ImageHrefResolver::default()
        },
        font: &*FONTS,
    };
    let tree = Tree::from_data(bytes, &Options::default(), &resolvers).map_err(broken)?;
    let size = tree.size().to_int_size();
    let (width, height) = (size.width(), size.height());
    check_size(width, height)?;
    let mut canvas = Pixmap::new(width, height).ok_or(PictureError::TooLarge { width, height })?;
    resvg::render(&tree, Transform::identity(), &mut canvas.as_mut());
    let (pixels, _) = canvas.data().as_chunks();
    Ok(Bitmap::new(width, height, pixels.to_vec()))
}

#[cfg(test)]
mod tests;
