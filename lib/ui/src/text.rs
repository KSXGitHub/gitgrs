//! Text of any size in cells of the same width, of which only what is on screen is laid out.

pub(crate) use area::{Area, AreaResponse, AreaStyle, RowStyle, TextArea, TextRows};
pub(crate) use grid::Grid;
pub(crate) use plain::{CodeStyle, PlainRows, ProseStyle, plain_area};
pub(crate) use row_index::RowIndex;

use crate::{
    env::{Effect, Env},
    widget::context_menu,
};
use egui::{Button, Response};
use std::borrow::Cow;

mod area;
mod cells;
mod grid;
mod legible;
mod measures;
mod order;
mod plain;
mod row_index;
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

/// Draw the menu of a text of which something may be selected.
pub(crate) fn copy_menu(
    response: &Response,
    selected: impl FnOnce() -> Option<String>,
    env: &mut Env<'_>,
) {
    context_menu(response, |ui| {
        let selected = selected();
        let copy = Button::new("Copy").shortcut_text("Ctrl+C");
        if ui.add_enabled(selected.is_some(), copy).clicked()
            && let Some(text) = selected
        {
            env.emit(Effect::CopyText(text));
        }
    });
}
