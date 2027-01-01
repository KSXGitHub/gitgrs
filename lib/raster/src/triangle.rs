use crate::{
    PixelRect,
    canvas::Band,
    fingerprint::Fingerprint,
    geometry::{Subpixel, first_centre_from},
    paint,
    pixel::Pixel,
    texture::{TexelPoint, Texture},
};
use std::ops::Range;

/// A vertex.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Corner {
    pub(crate) x: Subpixel,
    pub(crate) y: Subpixel,
    pub(crate) texel: TexelPoint,
    pub(crate) color: Pixel,
}

impl Corner {
    pub(crate) fn add_to(&self, fingerprint: Fingerprint) -> Fingerprint {
        fingerprint
            .with_pair(self.x.bits(), self.y.bits())
            .with_point(self.texel)
            .with(u64::from(self.color.bits()))
    }
}

/// The pixels whose centres may lie in the triangle.
pub(crate) fn bounds([first, second, third]: &[Corner; 3]) -> PixelRect {
    let left = first.x.min(second.x).min(third.x);
    let right = first.x.max(second.x).max(third.x);
    let top = first.y.min(second.y).min(third.y);
    let bottom = first.y.max(second.y).max(third.y);
    PixelRect::covered(left..right, top..bottom)
}

/// Paint the part of a triangle that lies in `area`, which has to be within its
/// [`bounds`].
pub(crate) fn paint(
    band: &mut Band<'_>,
    corners: &[Corner; 3],
    texture: Option<&Texture>,
    area: PixelRect,
) {
    let Some(outline) = Outline::new(corners) else {
        return;
    };
    let [first, second, third] = corners;
    let is_uniform = first.color == second.color && second.color == third.color;
    match texture {
        None if is_uniform => paint_uniform(band, &outline, first.color, area),
        None => paint_gradient(band, &outline, corners, area),
        Some(texture) => paint_textured(band, &outline, corners, texture, area),
    }
}

fn paint_uniform(band: &mut Band<'_>, outline: &Outline, color: Pixel, area: PixelRect) {
    for row in area.rows() {
        paint::fill(band.row(row, outline.columns(row, area)), color);
    }
}

fn paint_gradient(band: &mut Band<'_>, outline: &Outline, corners: &[Corner; 3], area: PixelRect) {
    let colors = outline.interpolate(corners.map(|corner| corner.color.channels()));
    for row in area.rows() {
        let columns = outline.columns(row, area);
        let colors = colors.along(columns.start, row);
        paint::shade(band.row(row, columns), colors);
    }
}

fn paint_textured(
    band: &mut Band<'_>,
    outline: &Outline,
    corners: &[Corner; 3],
    texture: &Texture,
    area: PixelRect,
) {
    let colors = outline.interpolate(corners.map(|corner| corner.color.channels()));
    let texels = outline.interpolate(corners.map(|corner| corner.texel));
    let filter = texture.filter(texels.steepness());
    for row in area.rows() {
        let columns = outline.columns(row, area);
        let tints = colors.along(columns.start, row);
        let samples = texels
            .along(columns.start, row)
            .map(|point| texture.sample(point, filter));
        let colors = samples
            .zip(tints)
            .map(|(sample, tint)| modulate(sample, tint));
        paint::shade(band.row(row, columns), colors);
    }
}

fn modulate(sample: [f32; 4], tint: [f32; 4]) -> [f32; 4] {
    let mut product = sample;
    for (channel, tint) in product.iter_mut().zip(tint) {
        *channel *= tint / 255.0;
    }
    product
}

/// The edges of a triangle that has an area.
///
/// Two triangles that share an edge compute the same crossings for it, because an
/// edge always runs from its upper end to its lower one. So no pixel between them
/// is left out and none is painted twice.
#[derive(Debug)]
struct Outline {
    origin: [f64; 2],
    /// From the first corner of the triangle to the second and to the third.
    sides: [[f64; 2]; 2],
    double_area: f64,
    upper: Edge,
    lower: Edge,
    long: Edge,
    is_long_left: bool,
}

impl Outline {
    fn new(corners: &[Corner; 3]) -> Option<Self> {
        let points = corners.map(|corner| [corner.x.to_pixels(), corner.y.to_pixels()]);
        let [first, second, third] = points;
        let sides = [difference(second, first), difference(third, first)];
        let double_area = cross_product(sides);
        if double_area == 0.0 {
            return None;
        }
        let (first, second) = by_height(first, second);
        let (second, lowest) = by_height(second, third);
        let (highest, middle) = by_height(first, second);
        let long = Edge::new(highest, lowest);
        let side_of_middle = cross_product([long.extent, difference(middle, highest)]);
        Some(Self {
            origin: points[0],
            sides,
            double_area,
            upper: Edge::new(highest, middle),
            lower: Edge::new(middle, lowest),
            long,
            is_long_left: side_of_middle < 0.0,
        })
    }

    /// The columns of `area` whose centres the triangle covers in this row.
    fn columns(&self, row: u16, area: PixelRect) -> Range<u16> {
        let height = f64::from(row) + 0.5;
        let is_above_middle = height < self.lower.start[1];
        let short = if is_above_middle {
            &self.upper
        } else {
            &self.lower
        };
        let long = self.long.crossing(height);
        let short = short.crossing(height);
        let (left, right) = if self.is_long_left {
            (long, short)
        } else {
            (short, long)
        };
        let left = first_centre_from(left).max(area.left).min(area.right);
        let right = first_centre_from(right).max(left).min(area.right);
        left..right
    }

    /// Spread the values at the three corners over the plane.
    fn interpolate<const CHANNELS: usize>(&self, corners: [[f32; CHANNELS]; 3]) -> Plane<CHANNELS> {
        let [first, second, third] = corners.map(|values| values.map(f64::from));
        let [[right, down], [other_right, other_down]] = self.sides;
        let to_second = difference(second, first);
        let to_third = difference(third, first);
        let per_column = combine(to_second, other_down, to_third, -down);
        let per_row = combine(to_third, right, to_second, -other_right);
        Plane {
            origin: self.origin,
            value: first,
            per_column: per_column.map(|slope| slope / self.double_area),
            per_row: per_row.map(|slope| slope / self.double_area),
        }
    }
}

#[derive(Debug)]
struct Edge {
    start: [f64; 2],
    extent: [f64; 2],
}

impl Edge {
    fn new(start: [f64; 2], end: [f64; 2]) -> Self {
        let extent = difference(end, start);
        Self { start, extent }
    }

    /// Where the edge is at a height between its ends.
    ///
    /// Multiplying before dividing keeps a crossing exact that falls on the centre
    /// of a pixel.
    fn crossing(&self, height: f64) -> f64 {
        let Self {
            start: [left, top],
            extent: [right, down],
        } = self;
        left + (height - top) * right / down
    }
}

/// Values that change steadily from one pixel to the next.
#[derive(Debug)]
struct Plane<const CHANNELS: usize> {
    origin: [f64; 2],
    value: [f64; CHANNELS],
    per_column: [f64; CHANNELS],
    per_row: [f64; CHANNELS],
}

impl<const CHANNELS: usize> Plane<CHANNELS> {
    /// The values at the centres of a row of pixels, from `column` to the right.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a colour and a texel need no more"
    )]
    fn along(&self, column: u16, row: u16) -> impl Iterator<Item = [f32; CHANNELS]> {
        let centre = [f64::from(column) + 0.5, f64::from(row) + 0.5];
        let [right, down] = difference(centre, self.origin);
        let change = combine(self.per_column, right, self.per_row, down);
        let start = combine(self.value, 1.0, change, 1.0).map(|value| value as f32);
        let step = self.per_column.map(|slope| slope as f32);
        (0..u16::MAX).map(move |offset| {
            let mut value = start;
            for (value, step) in value.iter_mut().zip(step) {
                *value += step * f32::from(offset);
            }
            value
        })
    }

    /// How far apart the values of two neighbouring pixels are at most.
    #[expect(clippy::cast_possible_truncation, reason = "it only chooses a filter")]
    fn steepness(&self) -> f32 {
        let length = |slopes: [f64; CHANNELS]| slopes.iter().map(|slope| slope * slope).sum();
        f64::max(length(self.per_column), length(self.per_row)).sqrt() as f32
    }
}

fn by_height(first: [f64; 2], second: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    if second[1] < first[1] {
        (second, first)
    } else {
        (first, second)
    }
}

fn cross_product([[right, down], [other_right, other_down]]: [[f64; 2]; 2]) -> f64 {
    right * other_down - other_right * down
}

fn difference<const CHANNELS: usize>(
    to: [f64; CHANNELS],
    from: [f64; CHANNELS],
) -> [f64; CHANNELS] {
    combine(to, 1.0, from, -1.0)
}

/// `left * left_weight + right * right_weight`
fn combine<const CHANNELS: usize>(
    left: [f64; CHANNELS],
    left_weight: f64,
    right: [f64; CHANNELS],
    right_weight: f64,
) -> [f64; CHANNELS] {
    let mut sum = left;
    for (sum, right) in sum.iter_mut().zip(right) {
        *sum = *sum * left_weight + right * right_weight;
    }
    sum
}
