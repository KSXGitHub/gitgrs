use crate::theme::Theme;
use egui::{CursorIcon, Id, Rect, Sense, Ui};

/// How far from a divider the pointer still gets hold of it.
const REACH: f32 = 4.0;
/// What neither side of a divider gets less than.
const MINIMUM: f32 = 120.0;

/// The way in which two areas are beside each other.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Axis {
    /// One left of the other.
    Horizontal,
    /// One above the other.
    Vertical,
}

/// Cut `rect` in two where the first part has a `size`, which the user changes by dragging.
pub(crate) fn split(
    ui: &Ui,
    id: Id,
    rect: Rect,
    axis: Axis,
    size: &mut f32,
    theme: &Theme,
) -> (Rect, Rect) {
    let whole = match axis {
        Axis::Horizontal => rect.width(),
        Axis::Vertical => rect.height(),
    };
    let fitting = |size: f32| size.min(whole - MINIMUM).max(MINIMUM.min(whole));
    let (_, divider, _) = cut(rect, axis, fitting(*size));
    let response = ui.interact(divider.expand(REACH), id, Sense::drag());
    let (cursor, moved) = match axis {
        Axis::Horizontal => (CursorIcon::ResizeHorizontal, response.drag_delta().x),
        Axis::Vertical => (CursorIcon::ResizeVertical, response.drag_delta().y),
    };
    if response.dragged() {
        *size = fitting(fitting(*size) + moved);
    }
    let (first, divider, second) = cut(rect, axis, fitting(*size));
    ui.painter().rect_filled(divider, 0.0, theme.surface.border);
    response.on_hover_and_drag_cursor(cursor);
    (first, second)
}

/// The first part, the divider and the second part.
fn cut(rect: Rect, axis: Axis, size: f32) -> (Rect, Rect, Rect) {
    match axis {
        Axis::Horizontal => {
            let middle = (rect.left() + size).round();
            let divider = Rect::from_x_y_ranges(middle..=middle + 1.0, rect.y_range());
            (
                rect.with_max_x(middle),
                divider,
                rect.with_min_x(middle + 1.0),
            )
        }
        Axis::Vertical => {
            let middle = (rect.top() + size).round();
            let divider = Rect::from_x_y_ranges(rect.x_range(), middle..=middle + 1.0);
            (
                rect.with_max_y(middle),
                divider,
                rect.with_min_y(middle + 1.0),
            )
        }
    }
}
