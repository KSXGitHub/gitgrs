//! A slow painter that follows the definition: every pixel asks every triangle
//! whether it covers the pixel's centre, in exact arithmetic.

use egui::{
    ClippedPrimitive, Color32, TextureFilter, TextureId, TextureOptions, TextureWrapMode,
    TexturesDelta,
    epaint::{ColorImage, ImageData, ImageDelta, Mesh, Primitive, Vertex},
};
use gitgrs_raster::{Canvas, PixelSize};
use std::collections::HashMap;

/// The steps per pixel that a vertex is rounded to.
const STEPS: f64 = 256.0;

/// Two correct painters may disagree about a texel whose border is this close.
const AMBIGUOUS: f64 = 1e-2;

#[derive(Clone)]
struct Image {
    image: ColorImage,
    options: TextureOptions,
}

/// What a layer may add to the difference. The canvas rounds the colour of the layer, its
/// alpha, and what it leaves of the layers below.
const ROUNDING: f64 = 2.0;

/// Red, green, blue and alpha, from 0 to 255.
type Channels = [f64; 4];

#[derive(Clone, Copy, Default)]
struct ReferencePixel {
    channels: Channels,
    /// How far the canvas may be from it.
    tolerance: f64,
    is_ambiguous: bool,
}

pub struct Reference {
    size: PixelSize,
    pixels: Vec<ReferencePixel>,
    textures: HashMap<TextureId, Image>,
}

impl Reference {
    pub fn paint(
        size: PixelSize,
        mut textures: TexturesDelta,
        primitives: &[ClippedPrimitive],
        pixels_per_point: f32,
        background: Color32,
    ) -> Self {
        let background = ReferencePixel {
            channels: channels(background),
            tolerance: 0.0,
            is_ambiguous: false,
        };
        let mut reference = Self {
            size,
            pixels: vec![background; size.area()],
            textures: HashMap::new(),
        };
        for (id, deltas) in textures.set.drain() {
            for delta in deltas {
                reference.set_texture(id, delta);
            }
        }
        textures.clear();
        for primitive in primitives {
            reference.paint_primitive(primitive, pixels_per_point);
        }
        reference
    }

    fn set_texture(&mut self, id: TextureId, delta: ImageDelta) {
        let ImageData::Color(source) = delta.image;
        let Some([left, top]) = delta.pos else {
            let image = Image {
                image: (*source).clone(),
                options: delta.options,
            };
            self.textures.insert(id, image);
            return;
        };
        let target = &mut self.textures.get_mut(&id).unwrap().image;
        for row in 0..source.height() {
            for column in 0..source.width() {
                target[(left + column, top + row)] = source[(column, row)];
            }
        }
    }

    fn paint_primitive(&mut self, primitive: &ClippedPrimitive, pixels_per_point: f32) {
        let clip = primitive.clip_rect;
        let edge = |position: f32| f64::from((position * pixels_per_point).round());
        let clip = [
            edge(clip.min.x),
            edge(clip.min.y),
            edge(clip.max.x),
            edge(clip.max.y),
        ];
        match &primitive.primitive {
            Primitive::Mesh(mesh) => {
                for indices in mesh.indices.as_chunks().0 {
                    self.paint_triangle(mesh, *indices, clip, pixels_per_point);
                }
            }
            Primitive::Clear(_) | Primitive::Callback(_) => {
                panic!("the reference paints meshes alone")
            }
        }
    }

    fn paint_triangle(&mut self, mesh: &Mesh, indices: [u32; 3], clip: [f64; 4], scale: f32) {
        let Some(texture) = self.textures.get(&mesh.texture_id).cloned() else {
            return;
        };
        let mut corners = indices.map(|index| mesh.vertices[index as usize]);
        if doubled_area(corners.map(|corner| position(&corner, scale))) < 0 {
            let [first, second, third] = corners;
            corners = [second, first, third];
        }
        let points = corners.map(|corner| position(&corner, scale));
        if doubled_area(points) == 0 {
            return;
        }
        let triangle = Triangle::new(&corners, points, &texture);
        let width = usize::from(self.size.width);
        for (index, pixel) in self.pixels.iter_mut().enumerate() {
            let position = [(index % width) as f64, (index / width) as f64];
            if contains(clip, position) && covers(points, position) {
                triangle.shade(pixel, position.map(|side| side + 0.5));
            }
        }
    }

    /// Fail unless every pixel of the canvas is as close as rounding allows.
    pub fn assert_matches(&self, canvas: &Canvas) {
        assert_eq!(canvas.size(), self.size);
        for (index, expected) in self.pixels.iter().enumerate() {
            if expected.is_ambiguous {
                continue;
            }
            let column = u16::try_from(index % usize::from(self.size.width)).unwrap();
            let row = u16::try_from(index / usize::from(self.size.width)).unwrap();
            let actual = channels(canvas.pixel(column, row).unwrap());
            let tolerance = expected.tolerance;
            let is_close = actual
                .iter()
                .zip(expected.channels)
                .all(|(actual, expected)| (actual - expected).abs() <= tolerance);
            assert!(
                is_close,
                "pixel ({column}, {row}) is {actual:?} rather than {:?}",
                expected.channels,
            );
        }
    }
}

struct Triangle<'scene> {
    points: [[f64; 2]; 3],
    texels: [[f64; 2]; 3],
    colors: [Channels; 3],
    texture: &'scene Image,
    filter: TextureFilter,
}

impl<'scene> Triangle<'scene> {
    fn new(corners: &[Vertex; 3], points: [[i64; 2]; 3], texture: &'scene Image) -> Self {
        let [width, height] = texture.image.resolution();
        let texels = corners.map(|corner| {
            [
                f64::from(corner.uv.x * width as f32),
                f64::from(corner.uv.y * height as f32),
            ]
        });
        let mut triangle = Self {
            points: points.map(|point| point.map(|steps| steps as f64 / STEPS)),
            texels,
            colors: corners.map(|corner| channels(corner.color)),
            texture,
            filter: texture.options.magnification,
        };
        let [column, row] = triangle.points[0];
        let here = triangle.texel([column, row]);
        let right = triangle.texel([column + 1.0, row]);
        let down = triangle.texel([column, row + 1.0]);
        let length = |to: [f64; 2]| f64::hypot(to[0] - here[0], to[1] - here[1]);
        if length(right).max(length(down)) > 1.0 {
            triangle.filter = texture.options.minification;
        }
        triangle
    }

    /// How much of each corner a point holds.
    fn weights(&self, [x, y]: [f64; 2]) -> [f64; 3] {
        let [a, b, c] = self.points;
        let side = |from: [f64; 2], to: [f64; 2], point: [f64; 2]| {
            (to[0] - from[0]) * (point[1] - from[1]) - (to[1] - from[1]) * (point[0] - from[0])
        };
        let area = side(a, b, c);
        let point = [x, y];
        [side(b, c, point), side(c, a, point), side(a, b, point)].map(|part| part / area)
    }

    fn texel(&self, point: [f64; 2]) -> [f64; 2] {
        blend(self.weights(point), self.texels)
    }

    fn shade(&self, pixel: &mut ReferencePixel, centre: [f64; 2]) {
        let color = blend(self.weights(centre), self.colors);
        let is_solid = self.texels[0] == self.texels[1] && self.texels[1] == self.texels[2];
        let texel = if is_solid {
            self.texels[0]
        } else {
            self.texel(centre)
        };
        let sample = self.texture.sample(texel, self.filter);
        let is_near_border = |position: f64| (position - position.round()).abs() < AMBIGUOUS;
        pixel.is_ambiguous |= self.filter == TextureFilter::Nearest
            && !is_solid
            && texel.into_iter().any(is_near_border);
        let transparency = 1.0 - color[3] * sample[3] / (255.0 * 255.0);
        for channel in 0..4 {
            let source = color[channel] * sample[channel] / 255.0;
            let sum = source + pixel.channels[channel] * transparency;
            pixel.channels[channel] = sum.min(255.0);
        }
        pixel.tolerance = pixel.tolerance * transparency + ROUNDING;
    }
}

impl Image {
    fn sample(&self, [x, y]: [f64; 2], filter: TextureFilter) -> Channels {
        match filter {
            TextureFilter::Nearest => self.texel(x.floor(), y.floor()),
            TextureFilter::Linear => {
                let (left, top) = ((x - 0.5).floor(), (y - 0.5).floor());
                let (to_right, to_bottom) = (x - 0.5 - left, y - 0.5 - top);
                let corners = [
                    (left, top, (1.0 - to_right) * (1.0 - to_bottom)),
                    (left + 1.0, top, to_right * (1.0 - to_bottom)),
                    (left, top + 1.0, (1.0 - to_right) * to_bottom),
                    (left + 1.0, top + 1.0, to_right * to_bottom),
                ];
                let mut sum = [0.0; 4];
                for (column, row, weight) in corners {
                    let texel = self.texel(column, row);
                    sum = std::array::from_fn(|channel| sum[channel] + texel[channel] * weight);
                }
                sum
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the wrapped position is in the texture"
    )]
    fn texel(&self, column: f64, row: f64) -> Channels {
        let [width, height] = self.image.resolution();
        let wrap = |position: f64, length: usize| {
            let length = length as f64;
            let wrapped = match self.options.wrap_mode {
                TextureWrapMode::ClampToEdge => position.clamp(0.0, length - 1.0),
                TextureWrapMode::Repeat => position.rem_euclid(length),
                TextureWrapMode::MirroredRepeat => {
                    let phase = position.rem_euclid(2.0 * length);
                    if phase < length {
                        phase
                    } else {
                        2.0 * length - 1.0 - phase
                    }
                }
            };
            wrapped as usize
        };
        channels(self.image[(wrap(column, width), wrap(row, height))])
    }
}

fn channels(color: Color32) -> Channels {
    color.to_array().map(f64::from)
}

fn blend<const CHANNELS: usize>(
    weights: [f64; 3],
    corners: [[f64; CHANNELS]; 3],
) -> [f64; CHANNELS] {
    std::array::from_fn(|channel| {
        let parts = weights.iter().zip(corners);
        parts.map(|(weight, corner)| weight * corner[channel]).sum()
    })
}

fn contains([left, top, right, bottom]: [f64; 4], [column, row]: [f64; 2]) -> bool {
    (left..right).contains(&column) && (top..bottom).contains(&row)
}

/// Where a vertex is, in steps. The position in pixels is an `f32` as in the rasteriser,
/// because one more digit can decide which step is the nearest.
#[expect(clippy::cast_possible_truncation, reason = "a scene is small")]
fn position(corner: &Vertex, scale: f32) -> [i64; 2] {
    [corner.pos.x, corner.pos.y].map(|points| (f64::from(points * scale) * STEPS).round() as i64)
}

fn doubled_area([a, b, c]: [[i64; 2]; 3]) -> i64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Whether a triangle with a positive area covers the centre of a pixel.
#[expect(clippy::cast_possible_truncation, reason = "a scene is small")]
fn covers(points: [[i64; 2]; 3], pixel: [f64; 2]) -> bool {
    let centre = pixel.map(|position| ((position + 0.5) * STEPS) as i64);
    let [a, b, c] = points;
    [(a, b), (b, c), (c, a)].into_iter().all(|(from, to)| {
        let side = doubled_area([from, to, centre]);
        // The inside is to the right of an edge that runs up, and below one that
        // runs to the right.
        let is_left_edge = to[1] < from[1];
        let is_top_edge = to[1] == from[1] && to[0] > from[0];
        side > 0 || side == 0 && (is_left_edge || is_top_edge)
    })
}
