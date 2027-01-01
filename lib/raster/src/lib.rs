//! Painting what egui draws into memory.
//!
//! A [`Rasterizer`] owns a [`Canvas`] and applies one [`Frame`] after another to
//! it. It repaints only the tiles whose content changed, and returns where they
//! are, so that a window uploads no more than that.
//!
//! Colours blend as in egui's own painters: premultiplied, in gamma space, with
//! a pixel belonging to the triangle that covers its centre.

pub use canvas::Canvas;
pub use gitgrs_tiles::{PixelRect, PixelSize};
pub use rasterizer::{Frame, Rasterizer};

mod canvas;
mod fingerprint;
mod geometry;
mod mesh;
mod paint;
mod painting;
mod pixel;
mod quad;
mod rasterizer;
mod scene;
mod texture;
mod threads;
mod tiles;
mod triangle;
