//! What the integration tests share.

#![allow(dead_code, reason = "each test file uses a part of it")]

pub mod reference;
pub mod scenes;

use egui::{ClippedPrimitive, Color32, TexturesDelta};
use gitgrs_raster::{Canvas, Frame, PixelRect, PixelSize, Rasterizer};
use std::num::NonZeroUsize;

pub const BACKGROUND: Color32 = Color32::from_rgb(30, 60, 90);

/// A rasteriser on one thread, so that a failure is easy to follow.
pub fn rasterizer(size: PixelSize) -> Rasterizer {
    Rasterizer::new(size).with_threads(NonZeroUsize::MIN)
}

pub fn paint(
    rasterizer: &mut Rasterizer,
    textures: TexturesDelta,
    primitives: &[ClippedPrimitive],
) -> Vec<PixelRect> {
    rasterizer.paint(Frame {
        textures,
        primitives,
        pixels_per_point: 1.0,
        background: BACKGROUND,
    })
}

/// The pixels that differ between two canvases of one size.
pub fn differences(left: &Canvas, right: &Canvas) -> Vec<(u16, u16)> {
    assert_eq!(left.size(), right.size());
    let size = left.size();
    (0..size.height)
        .flat_map(|row| (0..size.width).map(move |column| (column, row)))
        .filter(|(column, row)| left.pixel(*column, *row) != right.pixel(*column, *row))
        .collect()
}
