use crate::{
    fingerprint::Fingerprint,
    geometry::row_range,
    pixel::{Pixel, PixelBytes},
};
use egui::{
    TextureFilter, TextureId, TextureOptions, TextureWrapMode, TexturesDelta,
    epaint::{ColorImage, ImageData, ImageDelta},
};
use std::{collections::HashMap, ops::Range};

/// The side of the square blocks that a texture is fingerprinted in. Adding a
/// glyph to the font atlas then repaints the text whose glyphs share a block with
/// it, and no other.
const BLOCK: usize = 32;

/// A position in a texture, in texels from its top left corner.
pub(crate) type TexelPoint = [f32; 2];

/// A texel, which may be outside of its texture.
#[derive(Clone, Copy, Debug)]
struct TexelPosition {
    column: i64,
    row: i64,
}

impl TexelPosition {
    /// The texel that holds a point.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a cast of a float saturates"
    )]
    fn holding([x, y]: TexelPoint) -> Self {
        Self {
            column: x.floor() as i64,
            row: y.floor() as i64,
        }
    }

    fn next_column(self) -> Self {
        Self {
            column: self.column.saturating_add(1),
            ..self
        }
    }

    fn next_row(self) -> Self {
        Self {
            row: self.row.saturating_add(1),
            ..self
        }
    }
}

/// A square of [`BLOCK`] by [`BLOCK`] texels, or what the texture has of it.
#[derive(Clone, Copy, Debug)]
struct BlockPosition {
    column: usize,
    row: usize,
}

/// An image with the fingerprints of its parts.
#[derive(Debug)]
pub(crate) struct Texture {
    width: usize,
    height: usize,
    texels: Vec<PixelBytes>,
    options: TextureOptions,
    blocks: Vec<Fingerprint>,
}

impl Texture {
    pub(crate) fn new(image: &ColorImage, options: TextureOptions) -> Self {
        let [width, height] = image.resolution();
        let block_count = width.div_ceil(BLOCK).saturating_mul(height.div_ceil(BLOCK));
        let mut texture = Self {
            width,
            height,
            texels: image.pixels().iter().copied().map(to_bytes).collect(),
            options,
            blocks: vec![Fingerprint::EMPTY; block_count],
        };
        texture.refresh_blocks(0..width, 0..height);
        texture
    }

    /// Replace the texels from `left` and `top` on. Those that would land outside
    /// the texture are left out.
    fn update(&mut self, [left, top]: [usize; 2], image: &ColorImage) {
        let [width, height] = image.resolution();
        let columns = left..left.saturating_add(width).min(self.width);
        let rows = top..top.saturating_add(height).min(self.height);
        for (row, source) in rows.clone().zip(image.pixels().chunks_exact(width.max(1))) {
            let target = self.row_mut(row, columns.clone());
            for (target, source) in target.iter_mut().zip(source) {
                *target = to_bytes(*source);
            }
        }
        self.refresh_blocks(columns, rows);
    }

    pub(crate) fn size(&self) -> [f32; 2] {
        [self.width as f32, self.height as f32]
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.texels.is_empty()
    }

    /// Part of one row. Empty if any of it is outside the texture.
    pub(crate) fn row(&self, row: usize, columns: Range<usize>) -> &[PixelBytes] {
        row_range(self.width, row, columns)
            .and_then(|range| self.texels.get(range))
            .unwrap_or_default()
    }

    fn row_mut(&mut self, row: usize, columns: Range<usize>) -> &mut [PixelBytes] {
        row_range(self.width, row, columns)
            .and_then(|range| self.texels.get_mut(range))
            .unwrap_or_default()
    }

    /// The filter to use where neighbouring pixels are `texels_per_pixel` apart.
    pub(crate) fn filter(&self, texels_per_pixel: f32) -> TextureFilter {
        if texels_per_pixel > 1.0 {
            self.options.minification
        } else {
            self.options.magnification
        }
    }

    /// The colour at a point, with channels from 0 to 255.
    pub(crate) fn sample(&self, point: TexelPoint, filter: TextureFilter) -> [f32; 4] {
        match filter {
            TextureFilter::Nearest => self.texel(TexelPosition::holding(point)),
            TextureFilter::Linear => {
                let [x, y] = point;
                self.sample_linear([x - 0.5, y - 0.5])
            }
        }
    }

    /// Mix the four texels around a point that is measured from centre to centre.
    fn sample_linear(&self, [x, y]: TexelPoint) -> [f32; 4] {
        let (left, top) = (x.floor(), y.floor());
        let first = TexelPosition::holding([x, y]);
        let across = |texel: TexelPosition| {
            let next = self.texel(texel.next_column());
            mix(self.texel(texel), next, x - left)
        };
        let (upper, lower) = (across(first), across(first.next_row()));
        mix(upper, lower, y - top)
    }

    fn texel(&self, TexelPosition { column, row }: TexelPosition) -> [f32; 4] {
        let wrap_mode = self.options.wrap_mode;
        wrap(column, self.width, wrap_mode)
            .zip(wrap(row, self.height, wrap_mode))
            .and_then(|(column, row)| row.checked_mul(self.width)?.checked_add(column))
            .and_then(|index| self.texels.get(index))
            .copied()
            .map(Pixel::from_bytes)
            .unwrap_or_default()
            .channels()
    }

    /// The fingerprint of every texel that a shape can read whose texture
    /// coordinates stay between `from` and `to`.
    pub(crate) fn fingerprint(&self, from: TexelPoint, to: TexelPoint) -> Fingerprint {
        let [left, top] = from;
        let [right, bottom] = to;
        let [columns, rows] = match self.options.wrap_mode {
            TextureWrapMode::ClampToEdge => [
                reachable(left, right, self.width),
                reachable(top, bottom, self.height),
            ],
            TextureWrapMode::Repeat | TextureWrapMode::MirroredRepeat => {
                [0..self.width, 0..self.height]
            }
        };
        let options = Fingerprint::EMPTY
            .with(self.options.magnification as u64)
            .with(self.options.minification as u64)
            .with(self.options.wrap_mode as u64);
        let block_columns = blocks(&columns);
        blocks(&rows)
            .flat_map(|row| self.block_row(row, block_columns.clone()))
            .copied()
            .fold(options, Fingerprint::with_fingerprint)
    }

    fn block_row(&self, row: usize, columns: Range<usize>) -> &[Fingerprint] {
        row_range(self.width.div_ceil(BLOCK), row, columns)
            .and_then(|range| self.blocks.get(range))
            .unwrap_or_default()
    }

    fn refresh_blocks(&mut self, columns: Range<usize>, rows: Range<usize>) {
        let blocks_per_row = self.width.div_ceil(BLOCK);
        for row in blocks(&rows) {
            for column in blocks(&columns) {
                let fingerprint = self.fingerprint_block(BlockPosition { column, row });
                let index = row.saturating_mul(blocks_per_row).saturating_add(column);
                if let Some(block) = self.blocks.get_mut(index) {
                    *block = fingerprint;
                }
            }
        }
    }

    fn fingerprint_block(&self, block: BlockPosition) -> Fingerprint {
        let columns = block_extent(block.column, self.width);
        block_extent(block.row, self.height)
            .flat_map(|row| self.row(row, columns.clone()))
            .map(|texel| u64::from(u32::from_le_bytes(*texel)))
            .fold(Fingerprint::EMPTY, Fingerprint::with)
    }
}

/// The textures that egui has allocated.
#[derive(Debug, Default)]
pub(crate) struct TextureStore {
    textures: HashMap<TextureId, Texture>,
}

impl TextureStore {
    pub(crate) fn get(&self, id: TextureId) -> Option<&Texture> {
        self.textures.get(&id).filter(|texture| !texture.is_empty())
    }

    /// Create and change textures. Call it before painting.
    pub(crate) fn apply(&mut self, delta: &mut TexturesDelta) {
        for (id, changes) in delta.set.drain() {
            for change in changes {
                self.set(id, &change);
            }
        }
    }

    /// Drop the textures that egui is done with. Call it after painting.
    pub(crate) fn free(&mut self, delta: &mut TexturesDelta) {
        for id in delta.free.drain() {
            self.textures.remove(&id);
        }
    }

    fn set(&mut self, id: TextureId, change: &ImageDelta) {
        let ImageData::Color(image) = &change.image;
        let Some(position) = change.pos else {
            self.textures
                .insert(id, Texture::new(image, change.options));
            return;
        };
        if let Some(texture) = self.textures.get_mut(&id) {
            texture.options = change.options;
            texture.update(position, image);
        }
    }
}

fn to_bytes(color: egui::Color32) -> PixelBytes {
    Pixel::from(color).to_bytes()
}

fn mix(from: [f32; 4], to: [f32; 4], amount: f32) -> [f32; 4] {
    let [blue, green, red, alpha] = from;
    let [to_blue, to_green, to_red, to_alpha] = to;
    [
        blue + (to_blue - blue) * amount,
        green + (to_green - green) * amount,
        red + (to_red - red) * amount,
        alpha + (to_alpha - alpha) * amount,
    ]
}

/// The texel that `position` stands for. Nothing if the texture is empty.
fn wrap(position: i64, length: usize, mode: TextureWrapMode) -> Option<usize> {
    let length = i64::try_from(length).ok()?;
    let last = length.checked_sub(1).filter(|last| *last >= 0)?;
    let wrapped = match mode {
        TextureWrapMode::ClampToEdge => position.clamp(0, last),
        TextureWrapMode::Repeat => position.checked_rem_euclid(length)?,
        TextureWrapMode::MirroredRepeat => {
            let period = length.checked_mul(2)?;
            let phase = position.checked_rem_euclid(period)?;
            phase.min(period.checked_sub(1)?.checked_sub(phase)?)
        }
    };
    usize::try_from(wrapped).ok()
}

/// The texels that a filter can read between two coordinates, one of which may be
/// outside the texture.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cast of a float saturates"
)]
fn reachable(from: f32, to: f32, length: usize) -> Range<usize> {
    let last = length.saturating_sub(1);
    let start = (from.min(to) - 1.0) as usize;
    let end = (from.max(to) + 2.0) as usize;
    start.min(last)..end.clamp(1, length.max(1))
}

fn blocks(texels: &Range<usize>) -> Range<usize> {
    texels.start / BLOCK..texels.end.div_ceil(BLOCK)
}

fn block_extent(block: usize, length: usize) -> Range<usize> {
    let start = block.saturating_mul(BLOCK);
    start..start.saturating_add(BLOCK).min(length)
}

#[cfg(test)]
mod tests;
