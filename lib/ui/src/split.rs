use crate::{theme::Theme, widget::dragged_by};
use egui::{CursorIcon, Id, Rect, Sense, Ui};

const THICKNESS: f32 = 1.0;
/// How far from a divider the pointer still gets hold of it.
const REACH: f32 = 4.0;

/// The way in which two areas are beside each other.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Axis {
    /// One left of the other.
    Horizontal,
    /// One above the other.
    Vertical,
}

/// What is between two areas, and moved by dragging it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Divider {
    pub(crate) id: Id,
    pub(crate) axis: Axis,
    /// What each area needs to be of use.
    pub(crate) least: [f32; 2],
}

impl Divider {
    /// The size of the first area that comes closest to what the user has chosen. If there is
    /// too little room for both, the first gets no more than half.
    fn fitting(self, chosen: f32, whole: f32) -> f32 {
        let [first, second] = self.least;
        let rest = whole - THICKNESS - second;
        let most = if rest < first { whole / 2.0 } else { rest };
        chosen.max(first).min(most)
    }

    /// Cut `rect` in two where the first part has a `size`, which the user changes.
    pub(crate) fn split(self, ui: &Ui, rect: Rect, size: &mut f32, theme: &Theme) -> (Rect, Rect) {
        let axis = self.axis;
        let whole = match axis {
            Axis::Horizontal => rect.width(),
            Axis::Vertical => rect.height(),
        };
        let (_, divider, _) = cut(rect, axis, self.fitting(*size, whole));
        let response = ui.interact(divider.expand(REACH), self.id, Sense::DRAG);
        let (cursor, moved) = match axis {
            Axis::Horizontal => (CursorIcon::ResizeHorizontal, dragged_by(&response).x),
            Axis::Vertical => (CursorIcon::ResizeVertical, dragged_by(&response).y),
        };
        if response.dragged() {
            *size = self.fitting(self.fitting(*size, whole) + moved, whole);
        }
        let (first, divider, second) = cut(rect, axis, self.fitting(*size, whole));
        ui.painter().rect_filled(divider, 0.0, theme.surface.border);
        response.on_hover_and_drag_cursor(cursor);
        (first, second)
    }
}

/// The first part, the divider and the second part.
fn cut(rect: Rect, axis: Axis, size: f32) -> (Rect, Rect, Rect) {
    match axis {
        Axis::Horizontal => {
            let middle = (rect.left() + size).round();
            let divider = Rect::from_x_y_ranges(middle..=middle + THICKNESS, rect.y_range());
            (
                rect.with_max_x(middle),
                divider,
                rect.with_min_x(middle + THICKNESS),
            )
        }
        Axis::Vertical => {
            let middle = (rect.top() + size).round();
            let divider = Rect::from_x_y_ranges(rect.x_range(), middle..=middle + THICKNESS);
            (
                rect.with_max_y(middle),
                divider,
                rect.with_min_y(middle + THICKNESS),
            )
        }
    }
}

#[cfg(test)]
mod tests;
