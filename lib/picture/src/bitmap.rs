use crate::{PictureError, decode::check_size};
use std::array;

/// Red, green, blue and alpha. The colours have been multiplied with the alpha.
pub type Pixel = [u8; 4];

/// The pixels of a picture, row by row.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Bitmap {
    width: u32,
    height: u32,
    pixels: Vec<Pixel>,
}

impl Bitmap {
    /// Missing pixels are transparent.
    pub(crate) fn new(width: u32, height: u32, mut pixels: Vec<Pixel>) -> Self {
        let count = (width as usize).saturating_mul(height as usize);
        pixels.resize(count, Pixel::default());
        Self {
            width,
            height,
            pixels,
        }
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub fn pixels(&self) -> &[Pixel] {
        &self.pixels
    }

    /// The pixels of a row, or none under the last one.
    fn row(&self, row: u32) -> &[Pixel] {
        let width = self.width as usize;
        let start = (row as usize).saturating_mul(width);
        let end = start.saturating_add(width);
        self.pixels.get(start..end).unwrap_or_default()
    }

    /// How much each pixel differs, from black for the same colour to white. Where one of the
    /// pictures is smaller it counts as transparent.
    ///
    /// # Errors
    ///
    /// If the result is too large, which it can be if only one is wide and only the other is
    /// high.
    pub fn difference(&self, other: &Self) -> Result<Self, PictureError> {
        let width = self.width.max(other.width);
        let height = self.height.max(other.height);
        check_size(width, height)?;
        let mut pixels = Vec::new();
        for row in 0..height {
            let (ours, theirs) = (self.row(row), other.row(row));
            pixels.extend((0..width as usize).map(|column| {
                let at = |row: &[Pixel]| row.get(column).copied().unwrap_or_default();
                contrast(at(ours), at(theirs))
            }));
        }
        Ok(Self::new(width, height, pixels))
    }

    /// The picture at half the size.
    #[must_use]
    pub fn halved(&self) -> Self {
        let height = self.height.div_ceil(2);
        let mut pixels = Vec::new();
        for row in 0..height {
            let upper = row.saturating_mul(2);
            let lower = upper.saturating_add(1);
            let lower = lower.min(self.height.saturating_sub(1));
            let rows = pairs(self.row(upper)).zip(pairs(self.row(lower)));
            pixels.extend(rows.map(|(upper, lower)| average([upper, lower])));
        }
        Self::new(self.width.div_ceil(2), height, pixels)
    }
}

/// Two pixels after each other. The last one is there twice if it is alone.
fn pairs(row: &[Pixel]) -> impl Iterator<Item = [Pixel; 2]> {
    let (pairs, rest) = row.as_chunks();
    let rest = rest.first().map(|last| [*last; 2]);
    pairs.iter().copied().chain(rest)
}

fn average(pixels: [[Pixel; 2]; 2]) -> Pixel {
    array::from_fn(|channel| {
        let pixels = pixels.as_flattened().iter();
        let values = pixels.filter_map(|pixel| pixel.get(channel).copied());
        let sum: u16 = values.map(u16::from).sum();
        u8::try_from(sum / 4).unwrap_or(u8::MAX)
    })
}

fn contrast(old: Pixel, new: Pixel) -> Pixel {
    let [red, green, blue, alpha] = array::from_fn(|channel| {
        let of = |pixel: Pixel| pixel.get(channel).copied().unwrap_or_default();
        of(old).abs_diff(of(new))
    });
    // A colour that is there says more than the black that stands for a transparent one.
    [red.max(alpha), green.max(alpha), blue.max(alpha), u8::MAX]
}

#[cfg(test)]
mod tests;
