//! Text of any size in cells of the same width, of which only what is on screen is laid out.

pub(crate) use area::{Area, AreaResponse, AreaStyle, RowStyle, TextArea, TextRows};
pub(crate) use grid::Grid;
pub(crate) use plain::{CodeStyle, PlainRows, ProseStyle, plain_area};

mod area;
mod cells;
mod grid;
mod plain;
mod selection;
mod sheet;
