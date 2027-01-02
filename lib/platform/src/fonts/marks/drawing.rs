use super::NamedFont;
use egui::{
    Color32, ColorImage, FontDefinitions, FontFamily, FontId,
    epaint::{
        FontColorTransferFunction,
        text::{Fonts, Glyph, GlyphBitmap, RasterizedGlyph, TextOptions, ViewportKey},
    },
    vec2,
};
use std::{collections::HashMap, sync::Arc};

#[cfg(test)]
mod tests;

/// How far a letter reaches from where it starts, in font sizes. Hundreds of marks would
/// otherwise cover the lines around it.
const FARTHEST: f32 = 3.0;

/// Draws a letter with one font alone.
#[derive(Default)]
pub(super) struct Painter {
    /// By the name of the font.
    fonts: HashMap<String, Fonts>,
}

/// A picture, and where its left top corner is from the start of the base line, in pixels.
struct Part {
    left: i32,
    top: i32,
    image: ColorImage,
}

impl Painter {
    pub(super) fn draw(
        &mut self,
        font: &NamedFont,
        letter: String,
        size: f32,
        has_box: bool,
    ) -> Option<RasterizedGlyph> {
        let fonts = self
            .fonts
            .entry(font.name.clone())
            .or_insert_with(|| alone(font));
        // Empties the picture with the glyphs when it is getting full.
        fonts.begin_pass(options(), ViewportKey::default());
        let id = FontId::new(size, FontFamily::Proportional);
        let galley = fonts
            .with_pixels_per_point(1.0)
            .layout_no_wrap(letter, id, Color32::WHITE);
        let glyphs = &galley.rows.first()?.row.glyphs;
        let advance_px = glyphs.iter().map(|glyph| glyph.advance_width).sum();
        let atlas = fonts.texture_atlas().image();
        let mut parts: Vec<_> = glyphs
            .iter()
            .filter(|glyph| !glyph.uv_rect.is_nothing())
            .map(|glyph| Part::of_glyph(glyph, atlas))
            .collect();
        if has_box {
            let top = parts.iter().map(|part| part.top).min();
            parts.push(Part::box_above(top, advance_px, size));
        }
        Some(RasterizedGlyph {
            bitmap: join(&parts, size, glyphs.iter().any(|glyph| glyph.is_color))?,
            advance_px,
        })
    }
}

/// What stands for a mark without a letter that no font has.
pub(super) fn lone_box(size: f32) -> Option<RasterizedGlyph> {
    let advance_px = (size / 2.0).round();
    let part = Part::box_above(None, advance_px, size);
    Some(RasterizedGlyph {
        bitmap: join(&[part], size, false)?,
        advance_px,
    })
}

fn alone(font: &NamedFont) -> Fonts {
    let definitions = FontDefinitions {
        font_data: [(font.name.clone(), Arc::clone(&font.data))].into(),
        families: [(FontFamily::Proportional, vec![font.name.clone()])].into(),
    };
    Fonts::new(options(), definitions)
}

fn options() -> TextOptions {
    TextOptions {
        // The window applies its own to what comes out.
        color_transfer_function: FontColorTransferFunction::Off,
        ..TextOptions::default()
    }
}

/// Round as the painter does, and bring what is too far away to the end of what an `i32` holds.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the number is whole, and a cast from a float saturates"
)]
fn whole(length: f32) -> i32 {
    length.round() as i32
}

impl Part {
    fn of_glyph(glyph: &Glyph, atlas: &ColorImage) -> Self {
        let [left, top] = glyph.uv_rect.min.map(usize::from);
        let [right, bottom] = glyph.uv_rect.max.map(usize::from);
        let size = [right.saturating_sub(left), bottom.saturating_sub(top)];
        let corner = glyph.pos + glyph.uv_rect.offset;
        Self {
            left: whole(corner.x),
            top: whole(corner.y).saturating_sub(whole(glyph.pos.y)),
            image: atlas.region_by_pixels([left, top], size),
        }
    }

    /// Draw a small box in the middle above a letter, for the marks that no font has.
    fn box_above(top: Option<i32>, width: f32, size: f32) -> Self {
        let side = whole(size / 4.0).max(3);
        let line = length(whole(size / 14.0).max(1));
        let side_length = length(side);
        let end = side_length.saturating_sub(line);
        let is_line = |position: usize| position < line || position >= end;
        let pixels = (0..side_length).flat_map(|row| {
            (0..side_length).map(move |column| match is_line(row) || is_line(column) {
                true => Color32::WHITE,
                false => Color32::TRANSPARENT,
            })
        });
        Self {
            left: whole(width / 2.0).saturating_sub(side / 2),
            top: top
                .unwrap_or_else(|| whole(size / -2.0))
                .saturating_sub(side)
                .saturating_sub(1),
            image: ColorImage::new([side_length; 2], pixels.collect()),
        }
    }

    /// Paint on a picture whose left top corner is somewhere, as far as the two overlap.
    fn paint_on(&self, image: &mut ColorImage, [left, top]: [i32; 2]) {
        let width = image.width().max(1);
        let target_rows = image.pixels_mut().chunks_exact_mut(width);
        let rows = self.image.pixels().chunks_exact(self.image.width().max(1));
        for (target, source) in target_rows
            .skip(length(self.top.saturating_sub(top)))
            .zip(rows.skip(length(top.saturating_sub(self.top))))
        {
            target
                .iter_mut()
                .skip(length(self.left.saturating_sub(left)))
                .zip(source.iter().skip(length(left.saturating_sub(self.left))))
                .for_each(|(below, above)| *below = below.blend(*above));
        }
    }

    fn right(&self) -> i32 {
        self.left.saturating_add(extent(self.image.width()))
    }

    fn bottom(&self) -> i32 {
        self.top.saturating_add(extent(self.image.height()))
    }
}

fn length(pixels: i32) -> usize {
    usize::try_from(pixels).unwrap_or(0)
}

fn extent(pixels: usize) -> i32 {
    i32::try_from(pixels).unwrap_or(i32::MAX)
}

/// Put the parts of a letter into one picture, as far as they are near it. `None` if nothing
/// is left to see.
fn join(parts: &[Part], size: f32, is_color: bool) -> Option<GlyphBitmap> {
    let farthest = whole(FARTHEST * size);
    let nearest = farthest.saturating_neg();
    let left = parts.iter().map(|part| part.left).min()?.max(nearest);
    let top = parts.iter().map(|part| part.top).min()?.max(nearest);
    let right = parts.iter().map(Part::right).max()?.min(farthest);
    let bottom = parts.iter().map(Part::bottom).max()?.min(farthest);
    let [width, height] = [right.saturating_sub(left), bottom.saturating_sub(top)].map(length);
    if width == 0 || height == 0 {
        return None;
    }
    let mut image = ColorImage::filled([width, height], Color32::TRANSPARENT);
    for part in parts {
        part.paint_on(&mut image, [left, top]);
    }
    let [left, top] = [left, top].map(|start| start as f32);
    Some(GlyphBitmap {
        image,
        offset_px: vec2(left, top),
        is_color,
    })
}
