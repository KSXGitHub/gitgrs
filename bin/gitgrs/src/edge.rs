//! The edges that the user pulls at to resize a window without a frame of the window manager.

use egui::{CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2, vec2};
use gitgrs_platform::{ResizeEdge, Window};

/// How far from the edge the pointer may be, in points. To this egui adds its
/// `interact_radius`, unless there is something to click.
const THICKNESS: f32 = 3.0;
/// How long a side of a corner is.
const CORNER: f32 = 14.0;

/// An edge, how the pointer looks there, where it begins as a share of the window, and how far
/// it goes from there into the window. An edge without a width or a height is as long as the
/// window. The corners come last, because they are on top.
const EDGES: [(ResizeEdge, CursorIcon, Vec2, Vec2); 8] = [
    (
        ResizeEdge::North,
        CursorIcon::ResizeVertical,
        vec2(0.0, 0.0),
        vec2(0.0, THICKNESS),
    ),
    (
        ResizeEdge::South,
        CursorIcon::ResizeVertical,
        vec2(0.0, 1.0),
        vec2(0.0, -THICKNESS),
    ),
    (
        ResizeEdge::West,
        CursorIcon::ResizeHorizontal,
        vec2(0.0, 0.0),
        vec2(THICKNESS, 0.0),
    ),
    (
        ResizeEdge::East,
        CursorIcon::ResizeHorizontal,
        vec2(1.0, 0.0),
        vec2(-THICKNESS, 0.0),
    ),
    (
        ResizeEdge::NorthWest,
        CursorIcon::ResizeNwSe,
        vec2(0.0, 0.0),
        vec2(CORNER, CORNER),
    ),
    (
        ResizeEdge::NorthEast,
        CursorIcon::ResizeNeSw,
        vec2(1.0, 0.0),
        vec2(-CORNER, CORNER),
    ),
    (
        ResizeEdge::SouthWest,
        CursorIcon::ResizeNeSw,
        vec2(0.0, 1.0),
        vec2(CORNER, -CORNER),
    ),
    (
        ResizeEdge::SouthEast,
        CursorIcon::ResizeNwSe,
        vec2(1.0, 1.0),
        vec2(-CORNER, -CORNER),
    ),
];

/// Let the user resize the window. To be called when everything else has been drawn, as the
/// edges lie on top of it.
pub(crate) fn react(ui: &Ui, window: &mut Window) {
    if window.is_maximized() {
        return;
    }
    for (index, (edge, cursor, place, extent)) in EDGES.into_iter().enumerate() {
        let start = Pos2::ZERO + place * window.size();
        let extent = vec2(
            if extent.x == 0.0 {
                window.size().x
            } else {
                extent.x
            },
            if extent.y == 0.0 {
                window.size().y
            } else {
                extent.y
            },
        );
        let rect = Rect::from_two_pos(start, start + extent);
        let id = Id::unique("window edge").with(index);
        let response = ui.interact(rect, id, Sense::drag());
        if response.hovered() || response.dragged() {
            ui.set_cursor_icon(cursor);
        }
        if response.is_pointer_button_down_on() && ui.input(|input| input.pointer.primary_pressed())
        {
            window.begin_resize(edge);
        }
    }
}

#[cfg(test)]
mod tests;
