//! Pictures of a repository on screen.

use crate::notice::sentence;
use egui::{
    Color32, ColorImage, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2, pos2,
    vec2,
};
use gitgrs_git::{FileChange, FileMode, FileVersion, Repository};
use gitgrs_picture::{Bitmap, Format, Picture};

/// How many bytes a file may have to be decoded.
const MOST_BYTES: u64 = 256 << 20;
/// The part of a texture that is all of it.
pub(crate) const WHOLE: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1.0, 1.0),
};

/// A picture, along with the copy of it that is on screen.
pub(crate) struct ShownPicture {
    picture: Picture,
    /// The copy that was last drawn, by its index.
    texture: Option<(usize, TextureHandle)>,
}

/// How a file holds a picture, if its name says that it does.
pub(crate) fn format_of_file(version: &FileVersion) -> Option<Format> {
    let is_file = matches!(version.mode, FileMode::Regular | FileMode::Executable);
    Format::of(version.path.as_path()).filter(|_| is_file)
}

/// How a changed file holds a picture, if that is what both versions are.
pub(crate) fn format_of(change: &FileChange) -> Option<Format> {
    let (old, new) = (change.old.as_ref(), change.new.as_ref());
    let is_file =
        |version: &FileVersion| matches!(version.mode, FileMode::Regular | FileMode::Executable);
    if !old.into_iter().chain(new).all(is_file) {
        return None;
    }
    new.and_then(format_of_file)
        .or_else(|| old.and_then(format_of_file))
}

/// The bytes of a file, unless there are too many, or why there are none.
pub(crate) fn load(repository: &Repository, version: &FileVersion) -> Result<Vec<u8>, String> {
    let explain = |error: gitgrs_git::GitError| sentence(&error.to_string());
    let size = repository.raw_size(version).map_err(explain)?;
    if size > MOST_BYTES {
        return Err(format!(
            "The file is too large to be shown as a picture: {size} bytes.",
        ));
    }
    repository.raw_content(version).map_err(explain)
}

pub(crate) fn decode(bytes: &[u8], format: Format) -> Result<Bitmap, String> {
    Bitmap::decode(bytes, format).map_err(|error| error.to_string())
}

/// How much room a picture takes in points, where each of its pixels is one of the screen.
#[expect(
    clippy::cast_precision_loss,
    reason = "a picture that wide is refused when it is decoded"
)]
pub(crate) fn natural_size(width: u32, height: u32, pixels_per_point: f32) -> Vec2 {
    vec2(width as f32, height as f32) / pixels_per_point
}

/// Move a place to where a pixel of the screen starts. Otherwise a picture is blurred.
pub(crate) fn on_pixel(painter: &Painter, place: Pos2) -> Pos2 {
    let pixels = painter.pixels_per_point();
    let round = |value: f32| (value * pixels).round() / pixels;
    Pos2::new(round(place.x), round(place.y))
}

/// The size itself, or a smaller one of the same shape that is not wider than `width`.
pub(crate) fn fit(size: Vec2, width: f32) -> Vec2 {
    let scale = width.max(1.0) / size.x.max(1.0);
    size * scale.min(1.0)
}

impl ShownPicture {
    pub(crate) fn new(picture: Picture) -> Self {
        Self {
            picture,
            texture: None,
        }
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        (self.picture.width(), self.picture.height())
    }

    /// Draw the picture over the whole of `rect`, as strongly as `opacity` says.
    pub(crate) fn paint(&mut self, painter: &Painter, rect: Rect, opacity: f32) {
        let width = rect.width() * painter.pixels_per_point();
        let Some((level, bitmap)) = self.picture.level_for(width) else {
            return;
        };
        let known = self.texture.take().filter(|(known, _)| *known == level);
        let (_, texture) = self
            .texture
            .insert(known.unwrap_or_else(|| (level, upload(painter.ctx(), bitmap))));
        let tint = Color32::WHITE.gamma_multiply(opacity);
        painter.image(texture.id(), rect, WHOLE, tint);
    }
}

pub(crate) fn upload(context: &Context, bitmap: &Bitmap) -> TextureHandle {
    let size = [bitmap.width(), bitmap.height()];
    let size = size.map(|side| usize::try_from(side).unwrap_or(usize::MAX));
    let pixels = bitmap.pixels().iter();
    let pixels = pixels.map(|&[red, green, blue, alpha]| {
        Color32::from_rgba_premultiplied(red, green, blue, alpha)
    });
    let image = ColorImage::new(size, pixels.collect());
    context.load_texture("picture", image, TextureOptions::LINEAR)
}

#[cfg(test)]
mod tests;
