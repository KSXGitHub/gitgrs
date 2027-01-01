//! Decodes the pictures that a repository holds, and compares them.
//!
//! Anyone may have made them, so that a picture is refused before it takes too much memory,
//! and one that refers to another file is shown without it.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use bitmap::{Bitmap, Pixel};
pub use decode::{Format, PictureError};
pub use picture::{LONGEST_SIDE, Picture};

mod bitmap;
mod decode;
mod picture;
