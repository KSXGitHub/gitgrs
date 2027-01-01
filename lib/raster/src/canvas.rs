use crate::{
    PixelSize,
    geometry::row_range,
    pixel::{Pixel, PixelBytes},
};
use egui::Color32;
use std::{iter, ops::Range};

/// The most pixels of a canvas, which take 1 GiB. Four screens of 7680 x 4320 pixels need
/// half of them.
const MOST_PIXELS: usize = 1 << 28;

/// A picture in memory, row after row from the top, without padding.
///
/// A pixel is four bytes: blue, green, red and alpha, premultiplied. An X server
/// calls this BGRA or, where it ignores the last byte, BGRX.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Canvas {
    size: PixelSize,
    pixels: Vec<PixelBytes>,
}

impl Canvas {
    /// A transparent canvas. `None` if it would be too large, or if the memory for it
    /// cannot be had.
    #[must_use]
    pub fn new(size: PixelSize) -> Option<Self> {
        let area = Some(size.area()).filter(|area| *area <= MOST_PIXELS)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(area).ok()?;
        pixels.resize(area, Pixel::TRANSPARENT.to_bytes());
        Some(Self { size, pixels })
    }

    #[must_use]
    pub fn size(&self) -> PixelSize {
        self.size
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.pixels.as_flattened()
    }

    /// The bytes of one row within `columns`. Empty outside the canvas.
    #[must_use]
    pub fn row_bytes(&self, row: u16, columns: Range<u16>) -> &[u8] {
        row_range(
            usize::from(self.size.width),
            usize::from(row),
            widen(columns),
        )
        .and_then(|range| self.pixels.get(range))
        .unwrap_or_default()
        .as_flattened()
    }

    /// The colour of one pixel. Nothing outside the canvas.
    #[must_use]
    pub fn pixel(&self, column: u16, row: u16) -> Option<Color32> {
        let end = column.checked_add(1)?;
        let (bytes, _) = self.row_bytes(row, column..end).as_chunks();
        bytes
            .first()
            .copied()
            .map(Pixel::from_bytes)
            .map(Color32::from)
    }

    /// The pixels as red, green, blue and straight alpha, as an image file stores
    /// them.
    #[must_use]
    pub fn to_rgba(&self) -> Vec<u8> {
        self.pixels
            .iter()
            .copied()
            .map(Pixel::from_bytes)
            .map(Color32::from)
            .flat_map(|color| color.to_srgba_unmultiplied())
            .collect()
    }

    /// Cut the canvas into bands of `height` rows, each of which a thread of its
    /// own can paint.
    pub(crate) fn bands(&mut self, height: u16) -> impl Iterator<Item = Band<'_>> {
        let width = self.size.width;
        let length = PixelSize::new(width, height).area();
        let mut rest = &mut *self.pixels;
        let next = move || {
            let band = rest.split_off_mut(..length.min(rest.len()))?;
            (!band.is_empty()).then_some(band)
        };
        iter::from_fn(next)
            .zip((0..).step_by(usize::from(height.max(1))))
            .map(move |(pixels, top)| Band { pixels, width, top })
    }
}

/// Some neighbouring rows of a canvas.
#[derive(Debug)]
pub(crate) struct Band<'canvas> {
    pixels: &'canvas mut [PixelBytes],
    width: u16,
    top: u16,
}

impl Band<'_> {
    /// Part of one row, addressed by where it is on the canvas. Empty if any of it
    /// is outside the band.
    pub(crate) fn row(&mut self, row: u16, columns: Range<u16>) -> &mut [PixelBytes] {
        row.checked_sub(self.top)
            .and_then(|row| row_range(usize::from(self.width), row.into(), widen(columns)))
            .and_then(|range| self.pixels.get_mut(range))
            .unwrap_or_default()
    }
}

fn widen(columns: Range<u16>) -> Range<usize> {
    usize::from(columns.start)..usize::from(columns.end)
}

#[cfg(test)]
mod tests;
