use crate::{
    PixelRect,
    fingerprint::Fingerprint,
    geometry::{Subpixel, covered},
    pixel::Pixel,
    quad::Quad,
    scene::{Command, Shape, TextureIndex},
    texture::{TexelPoint, Texture},
    triangle::{self, Corner},
};

/// How far from a whole number a texture coordinate may be, in texels, for its
/// shape to be a copy of the texels.
const TEXEL_TOLERANCE: f32 = 1.0 / 64.0;

/// Where [`egui::epaint::WHITE_UV`] is in every texture.
const WHITE: TexelPoint = [0.0; 2];

/// What the triangles of a mesh have in common.
pub(crate) struct MeshSource<'frame> {
    /// The vertices. A vertex that cannot be drawn is nothing.
    pub(crate) corners: &'frame [Option<Corner>],
    pub(crate) texture: &'frame Texture,
    pub(crate) index: TextureIndex,
    pub(crate) clip: PixelRect,
}

/// Turns the triangles of one mesh into the cheapest commands that paint them.
pub(crate) struct MeshBuilder<'frame> {
    source: MeshSource<'frame>,
    commands: &'frame mut Vec<Command>,
    /// The texel that egui keeps white for shapes without a texture.
    white: Pixel,
}

impl<'frame> MeshBuilder<'frame> {
    pub(crate) fn new(source: MeshSource<'frame>, commands: &'frame mut Vec<Command>) -> Self {
        Self {
            white: sample_solid(source.texture, WHITE),
            source,
            commands,
        }
    }

    pub(crate) fn add_triangles(mut self, indices: &[u32]) {
        let corners = self.source.corners;
        let (triangles, _) = indices.as_chunks();
        let mut triangles = triangles
            .iter()
            .filter_map(|triangle| look_up(corners, triangle))
            .peekable();
        while let Some(triangle) = triangles.next() {
            let quad = triangles
                .peek()
                .and_then(|next| Quad::from_triangles(&triangle, next));
            if let Some(quad) = quad {
                triangles.next();
                self.add_quad(&quad);
            } else {
                self.add_triangle(triangle);
            }
        }
    }

    fn add_quad(&mut self, quad: &Quad) {
        let area = covered(quad.columns(), quad.rows()).intersect(self.source.clip);
        if area.is_empty() {
            return;
        }
        let Quad {
            top_left,
            bottom_right,
        } = *quad;
        if top_left.texel == bottom_right.texel {
            let color = self.solid(top_left.texel).modulate(top_left.color);
            self.push(Shape::Fill(color), area, Fingerprint::EMPTY);
        } else if let Some(origin) = copied_texels(quad, self.source.texture) {
            let blit = Shape::Blit {
                texture: self.source.index,
                origin,
                tint: top_left.color,
            };
            let texels = self
                .source
                .texture
                .fingerprint(top_left.texel, bottom_right.texel);
            self.push(blit, area, texels);
        } else {
            for half in quad.triangles() {
                self.add_triangle(half);
            }
        }
    }

    fn add_triangle(&mut self, corners: [Corner; 3]) {
        let area = triangle::bounds(&corners).intersect(self.source.clip);
        if area.is_empty() {
            return;
        }
        let [first, second, third] = corners.map(|corner| corner.texel);
        if first == second && second == third {
            let solid = self.solid(first);
            let corners = corners.map(|corner| Corner {
                texel: [0.0; 2],
                color: solid.modulate(corner.color),
                ..corner
            });
            let shape = Shape::Triangle {
                texture: None,
                corners,
            };
            self.push(shape, area, Fingerprint::EMPTY);
            return;
        }
        let smallest = smallest(smallest(first, second), third);
        let largest = largest(largest(first, second), third);
        let shape = Shape::Triangle {
            texture: Some(self.source.index),
            corners,
        };
        self.push(
            shape,
            area,
            self.source.texture.fingerprint(smallest, largest),
        );
    }

    /// The colour of a shape whose texture coordinates are all the same.
    fn solid(&self, texel: TexelPoint) -> Pixel {
        if texel == WHITE {
            self.white
        } else {
            sample_solid(self.source.texture, texel)
        }
    }

    fn push(&mut self, shape: Shape, area: PixelRect, texels: Fingerprint) {
        if shape.is_invisible() {
            return;
        }
        self.commands.push(Command::new(shape, area, texels));
    }
}

fn sample_solid(texture: &Texture, texel: TexelPoint) -> Pixel {
    // Neighbouring pixels all show this point.
    let filter = texture.filter(0.0);
    Pixel::from_channels(texture.sample(texel, filter))
}

fn look_up(corners: &[Option<Corner>], triangle: &[u32; 3]) -> Option<[Corner; 3]> {
    let corner = |index: u32| corners.get(index as usize).copied().flatten();
    let [first, second, third] = *triangle;
    Some([corner(first)?, corner(second)?, corner(third)?])
}

/// The texel that belongs on the top left pixel of the canvas, if each pixel of
/// the quad shows exactly one texel.
fn copied_texels(quad: &Quad, texture: &Texture) -> Option<[i32; 2]> {
    let [width, height] = texture.size();
    let Quad {
        top_left,
        bottom_right,
    } = quad;
    let [first_column, first_row] = top_left.texel;
    let [last_column, last_row] = bottom_right.texel;
    let columns = [(top_left.x, first_column), (bottom_right.x, last_column)];
    let rows = [(top_left.y, first_row), (bottom_right.y, last_row)];
    Some([copied_axis(columns, width)?, copied_axis(rows, height)?])
}

fn copied_axis([start, end]: [(Subpixel, f32); 2], length: f32) -> Option<i32> {
    let (first_pixel, first_texel) = whole_stop(start, length)?;
    let (last_pixel, last_texel) = whole_stop(end, length)?;
    let origin = first_texel.checked_sub(first_pixel)?;
    (last_texel.checked_sub(last_pixel)? == origin).then_some(origin)
}

/// The pixel and the texel that a side of a quad lies between, if it is between two
/// of both. This runs for every glyph, so it rounds without calling the C library.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a cast of a float saturates"
)]
fn whole_stop((position, texel): (Subpixel, f32), length: f32) -> Option<(i32, i32)> {
    let pixel = position.to_whole_pixels()?;
    let whole_texel = (texel + 0.5) as i32;
    let is_whole = (texel - whole_texel as f32).abs() < TEXEL_TOLERANCE;
    let is_inside = whole_texel >= 0 && whole_texel as f32 <= length;
    (is_whole && is_inside).then_some((pixel, whole_texel))
}

fn smallest([x, y]: TexelPoint, [other_x, other_y]: TexelPoint) -> TexelPoint {
    [x.min(other_x), y.min(other_y)]
}

fn largest([x, y]: TexelPoint, [other_x, other_y]: TexelPoint) -> TexelPoint {
    [x.max(other_x), y.max(other_y)]
}

#[cfg(test)]
mod tests;
