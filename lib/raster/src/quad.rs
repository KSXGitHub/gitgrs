use crate::{geometry::Subpixel, triangle::Corner};
use std::ops::Range;

/// An upright rectangle of one colour, whose texture is upright too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Quad {
    pub(crate) top_left: Corner,
    pub(crate) bottom_right: Corner,
}

impl Quad {
    /// The rectangle that two triangles make together, if they do.
    pub(crate) fn from_triangles(first: &[Corner; 3], second: &[Corner; 3]) -> Option<Self> {
        let color = first[0].color;
        if first
            .iter()
            .chain(second)
            .any(|corner| corner.color != color)
        {
            return None;
        }
        let quad = Self::around(first)?;
        let halves = [quad.corners_of(first)?, quad.corners_of(second)?];
        CornerSet::are_halves(halves).then_some(quad)
    }

    /// The bounds of a triangle, with the texture coordinates found on each side.
    fn around(corners: &[Corner; 3]) -> Option<Self> {
        let left = corners.iter().min_by_key(|corner| corner.x)?;
        let right = corners.iter().max_by_key(|corner| corner.x)?;
        let top = corners.iter().min_by_key(|corner| corner.y)?;
        let bottom = corners.iter().max_by_key(|corner| corner.y)?;
        Some(Self {
            top_left: Corner {
                y: top.y,
                texel: [left.texel[0], top.texel[1]],
                ..*left
            },
            bottom_right: Corner {
                y: bottom.y,
                texel: [right.texel[0], bottom.texel[1]],
                ..*right
            },
        })
    }

    /// Which corners of the quad a triangle has. Nothing if one of its own is
    /// somewhere else or shows another texel.
    fn corners_of(&self, triangle: &[Corner; 3]) -> Option<CornerSet> {
        let Self {
            top_left,
            bottom_right,
        } = self;
        let mut corners = CornerSet::default();
        for Corner { x, y, texel, .. } in triangle {
            let [column, row] = *texel;
            let is_left = *x == top_left.x && column == top_left.texel[0];
            let is_right = *x == bottom_right.x && column == bottom_right.texel[0];
            let is_top = *y == top_left.y && row == top_left.texel[1];
            let is_bottom = *y == bottom_right.y && row == bottom_right.texel[1];
            corners.insert(match (is_left, is_right, is_top, is_bottom) {
                (true, _, true, _) => CornerSet::TOP_LEFT,
                (_, true, true, _) => CornerSet::TOP_RIGHT,
                (true, _, _, true) => CornerSet::BOTTOM_LEFT,
                (_, true, _, true) => CornerSet::BOTTOM_RIGHT,
                _ => return None,
            });
        }
        Some(corners)
    }

    /// The same rectangle as two triangles.
    pub(crate) fn triangles(&self) -> [[Corner; 3]; 2] {
        let Self {
            top_left,
            bottom_right,
        } = *self;
        let top_right = Corner {
            x: bottom_right.x,
            texel: [bottom_right.texel[0], top_left.texel[1]],
            ..top_left
        };
        let bottom_left = Corner {
            x: top_left.x,
            texel: [top_left.texel[0], bottom_right.texel[1]],
            ..bottom_right
        };
        [
            [top_left, top_right, bottom_left],
            [top_right, bottom_left, bottom_right],
        ]
    }

    pub(crate) fn columns(&self) -> Range<Subpixel> {
        self.top_left.x..self.bottom_right.x
    }

    pub(crate) fn rows(&self) -> Range<Subpixel> {
        self.top_left.y..self.bottom_right.y
    }
}

/// Some of the four corners of a quad, one bit each.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct CornerSet(u8);

impl CornerSet {
    const TOP_LEFT: Self = Self(0b0001);
    const TOP_RIGHT: Self = Self(0b0010);
    const BOTTOM_LEFT: Self = Self(0b0100);
    const BOTTOM_RIGHT: Self = Self(0b1000);
    const ALL: Self = Self(0b1111);
    const DIAGONALS: [Self; 2] = [
        Self(Self::TOP_LEFT.0 | Self::BOTTOM_RIGHT.0),
        Self(Self::TOP_RIGHT.0 | Self::BOTTOM_LEFT.0),
    ];

    fn insert(&mut self, corner: Self) {
        self.0 |= corner.0;
    }

    /// Whether two triangles cover the quad without covering any of it twice. Each
    /// then leaves out one corner, and the two are opposite.
    fn are_halves([first, second]: [Self; 2]) -> bool {
        let left_out = Self((first.0 & second.0) ^ Self::ALL.0);
        let is_whole = first.0 | second.0 == Self::ALL.0;
        is_whole && Self::DIAGONALS.contains(&left_out)
    }
}

#[cfg(test)]
mod tests;
