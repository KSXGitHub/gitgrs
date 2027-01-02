//! Text of any size in cells of the same width, of which only what is on screen is laid out.

pub(crate) use area::{Area, AreaResponse, AreaStyle, LinkTarget, RowStyle, TextArea, TextRows};
pub(crate) use grid::Grid;
pub(crate) use plain::{CodeStyle, NamedPerson, PlainRows, ProseStyle, plain_area};
pub(crate) use row_index::RowIndex;

use crate::{
    env::{Effect, Env},
    widget::context_menu,
};
use egui::{Button, Response};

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
