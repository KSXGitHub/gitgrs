use gitgrs_raster::{PixelRect, PixelSize};
use std::mem::take;

#[cfg(test)]
mod tests;

/// More areas than this take longer to ask for than the area around them.
const MOST_AREAS: usize = 64;

/// The areas of the canvas that the window does not show yet.
#[derive(Debug, Default)]
pub(crate) struct Stale(Vec<PixelRect>);

impl Stale {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn add(&mut self, areas: impl IntoIterator<Item = PixelRect>) {
        let Self(stale) = self;
        stale.extend(areas);
        if stale.len() > MOST_AREAS {
            let around = take(stale).into_iter().reduce(union);
            stale.extend(around);
        }
    }

    /// Hand over the areas, without what lies outside of a canvas of this size.
    pub(crate) fn take_within(&mut self, size: PixelSize) -> Vec<PixelRect> {
        let Self(stale) = self;
        take(stale)
            .into_iter()
            .map(|area| area.intersect(size.into()))
            .filter(|area| !area.is_empty())
            .collect()
    }
}

fn union(one: PixelRect, other: PixelRect) -> PixelRect {
    PixelRect {
        left: one.left.min(other.left),
        top: one.top.min(other.top),
        right: one.right.max(other.right),
        bottom: one.bottom.max(other.bottom),
    }
}
