use crate::{
    PixelRect,
    canvas::Band,
    paint,
    pixel::{Pixel, PixelBytes},
    scene::{Command, Shape, TextureIndex},
    texture::Texture,
    triangle,
};
use std::ops::Range;

/// Everything that is read to paint a tile.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Painting<'frame> {
    pub(crate) background: Pixel,
    pub(crate) commands: &'frame [Command],
    /// What a [`TextureIndex`] selects from.
    pub(crate) textures: &'frame [&'frame Texture],
}

impl Painting<'_> {
    /// Paint `area` from scratch with the commands at `indices`.
    pub(crate) fn paint(&self, band: &mut Band<'_>, area: PixelRect, indices: &[u32]) {
        replace(band, area, self.background);
        let commands = indices
            .iter()
            .filter_map(|index| self.commands.get(*index as usize));
        for command in commands {
            self.paint_shape(band, &command.shape, area.intersect(command.area));
        }
    }

    fn paint_shape(&self, band: &mut Band<'_>, shape: &Shape, area: PixelRect) {
        match shape {
            Shape::Fill(color) => {
                for row in area.rows() {
                    paint::fill(band.row(row, area.columns()), *color);
                }
            }
            Shape::Replace(color) => replace(band, area, *color),
            Shape::Blit {
                texture,
                origin,
                tint,
            } => {
                if let Some(texture) = self.texture(*texture) {
                    blit(
                        band,
                        area,
                        &Source {
                            texture,
                            origin: *origin,
                        },
                        *tint,
                    );
                }
            }
            Shape::Triangle { texture, corners } => {
                let texture = texture.and_then(|index| self.texture(index));
                triangle::paint(band, corners, texture, area);
            }
        }
    }

    fn texture(&self, index: TextureIndex) -> Option<&Texture> {
        self.textures.get(index.get()).copied()
    }
}

fn replace(band: &mut Band<'_>, area: PixelRect, color: Pixel) {
    for row in area.rows() {
        band.row(row, area.columns()).fill(color.to_bytes());
    }
}

fn blit(band: &mut Band<'_>, area: PixelRect, source: &Source<'_>, tint: Pixel) {
    for row in area.rows() {
        let pixels = band.row(row, area.columns());
        paint::blit(pixels, source.row(row, area.columns()), tint);
    }
}

/// A texture, shifted to where a shape shows it.
struct Source<'frame> {
    texture: &'frame Texture,
    /// The texel that falls on the top left pixel of the canvas.
    origin: [i32; 2],
}

impl Source<'_> {
    fn row(&self, row: u16, columns: Range<u16>) -> &[PixelBytes] {
        let [column_shift, row_shift] = self.origin;
        let texel = |pixel: u16, shift: i32| {
            usize::try_from(i32::from(pixel).saturating_add(shift)).unwrap_or(usize::MAX)
        };
        let columns = texel(columns.start, column_shift)..texel(columns.end, column_shift);
        self.texture.row(texel(row, row_shift), columns)
    }
}
