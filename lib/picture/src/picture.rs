use crate::Bitmap;

/// The longest side that a picture is kept with. It is what a texture of egui can have.
pub const LONGEST_SIDE: u32 = 2048;
/// A picture this small is not halved again.
const SHORT_SIDE: u32 = 64;

/// A picture in several sizes, each half of the one before, so that a small one is not drawn
/// from a few of many pixels.
#[derive(Clone, Debug)]
pub struct Picture {
    width: u32,
    height: u32,
    levels: Vec<Bitmap>,
}

impl From<Bitmap> for Picture {
    fn from(bitmap: Bitmap) -> Self {
        let (width, height) = (bitmap.width(), bitmap.height());
        let longest = |bitmap: &Bitmap| bitmap.width().max(bitmap.height());
        let mut bitmap = bitmap;
        while longest(&bitmap) > LONGEST_SIDE {
            bitmap = bitmap.halved();
        }
        let mut levels = Vec::new();
        while longest(&bitmap) > SHORT_SIDE {
            let half = bitmap.halved();
            levels.push(bitmap);
            bitmap = half;
        }
        levels.push(bitmap);
        Self {
            width,
            height,
            levels,
        }
    }
}

impl Picture {
    /// How wide the picture itself is.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// How high the picture itself is.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The smallest copy that has enough pixels for a width on screen, and its index.
    #[must_use]
    pub fn level_for(&self, width: f32) -> Option<(usize, &Bitmap)> {
        #[expect(clippy::cast_precision_loss, reason = "it is at most `LONGEST_SIDE`")]
        let is_enough = |bitmap: &&Bitmap| bitmap.width() as f32 >= width;
        let enough = self.levels.iter().take_while(is_enough).count();
        let index = enough.saturating_sub(1);
        Some((index, self.levels.get(index)?))
    }
}

#[cfg(test)]
mod tests;
