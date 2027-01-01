//! Text of any size in cells of the same width, of which only what is on screen is laid out.

pub(crate) use area::{Area, AreaResponse, AreaStyle, RowStyle, TextArea, TextRows};
pub(crate) use grid::Grid;
pub(crate) use plain::{CodeStyle, PlainRows, ProseStyle, plain_area};

use std::borrow::Cow;

mod area;
mod cells;
mod grid;
mod measures;
mod plain;
mod selection;
mod sheet;

/// The text that some bytes are meant to be.
pub(crate) fn decode(bytes: &[u8]) -> Cow<'_, str> {
    // Checking the bytes first is many times faster, because they are nearly always right.
    match str::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(_) => String::from_utf8_lossy(bytes),
    }
}
