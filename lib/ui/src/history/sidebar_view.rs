use super::sidebar::{Mark, Row, RowKey, divergence_text};
use crate::{
    icon::Icon,
    list::{Branch, Entry, List},
    scroll::Scroll,
    theme::{SMALL_TEXT_SIZE, TEXT_SIZE, Theme},
    widget::{elide_middle, elided, inside, with_tooltip},
};
use egui::{Align2, Color32, CornerRadius, FontId, Id, Painter, Rect, Response, Ui, pos2, vec2};
use gitgrs_git::{Divergence, RefName};
use gitgrs_text::spell_controls_in_lines;
use gitgrs_viewport::Rows;
use std::collections::HashMap;

pub(super) const HEIGHT: u32 = 36;
const INDENT: f32 = 12.0;
/// What is left of a row that is under no header.
const MARGIN: f32 = 24.0;
/// How much room the arrow of a header takes.
const ARROW: f32 = 22.0;

pub(crate) struct Sidebar<'frame> {
    pub(crate) rows: &'frame [Row],
    pub(crate) selected: &'frame RowKey,
    pub(crate) divergences: &'frame HashMap<RefName, Divergence>,
    pub(crate) theme: &'frame Theme,
}

/// What the user did to the sidebar.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct SidebarAction {
    pub(crate) selected: Option<RowKey>,
    /// A ref that was double-clicked.
    pub(crate) activated: Option<RowKey>,
    /// A header that was opened or closed.
    pub(crate) toggled: Option<RowKey>,
}

/// How far a row is from the left.
fn indentation(row: &Row) -> f32 {
    MARGIN + INDENT * f32::from(row.depth)
}

impl Branch for Row {
    fn depth(&self) -> u16 {
        self.depth.into()
    }

    fn is_open(&self) -> Option<bool> {
        self.is_open
    }
}

impl Sidebar<'_> {
    /// Draw the rows. `menu` is called for each of them.
    pub(crate) fn show(
        &self,
        ui: &mut Ui,
        rect: Rect,
        scroll: &mut Scroll,
        mut menu: impl FnMut(&Row, &Response),
    ) -> SidebarAction {
        let list = List {
            id: Id::unique("sidebar"),
            rect,
            rows: Rows {
                count: self.rows.len(),
                height: HEIGHT,
            },
            selected: self.rows.iter().position(|row| row.key == *self.selected),
            theme: self.theme,
        };
        let mut toggled = None;
        let key = |row: usize| self.rows.get(row).map(|row| &row.key);
        let mut action = list.show(&inside(ui, rect), scroll, key, |ui, entry| {
            let Some(row) = self.rows.get(entry.index) else {
                return;
            };
            entry.describe(&row.label);
            self.paint(ui, entry, row);
            menu(row, &entry.response);
            if row.is_open.is_some() && self.is_on_arrow(entry, row) {
                toggled = Some(row.key.clone());
            }
        });
        let turned = action.turn(list.selected, self.rows);
        if let Some(row) = action.selected {
            scroll.reveal_row(list.rows, row);
        }
        let key = |row: usize| key(row).cloned();
        let toggled = toggled.or_else(|| turned.and_then(key));
        let activated = action.activated.and_then(|row| self.rows.get(row));
        let is_header = activated.is_some_and(|row| row.is_open.is_some());
        let activated = activated.map(|row| row.key.clone());
        SidebarAction {
            selected: action.selected.and_then(key),
            toggled: toggled.or_else(|| activated.clone().filter(|_| is_header)),
            activated: activated.filter(|_| !is_header),
        }
    }

    /// Whether the arrow of a header was clicked.
    fn is_on_arrow(&self, entry: &Entry, row: &Row) -> bool {
        let position = entry.response.interact_pointer_pos();
        let end = entry.rect.left() + indentation(row) + ARROW;
        let is_left = position.is_some_and(|position| position.x < end);
        // The second click of two has toggled the header as well.
        entry.response.clicked() && !entry.response.double_clicked() && is_left
    }

    fn paint(&self, ui: &Ui, entry: &Entry, row: &Row) {
        let painter = ui.painter_at(entry.rect);
        let rect = entry.rect;
        let surface = &self.theme.surface;
        let radius = CornerRadius {
            ne: 18,
            se: 18,
            ..CornerRadius::ZERO
        };
        let (fill, ink) = if entry.is_selected {
            (Some(surface.selected), self.theme.ink.on_selected)
        } else {
            let fill = entry.response.hovered().then_some(surface.hovered);
            (fill, self.theme.ink.text)
        };
        if let Some(fill) = fill {
            painter.rect_filled(rect, radius, fill);
        }
        let left = self.paint_icons(&painter, rect, row, ink);
        let right = self.paint_remark(ui, entry, row);
        let font = FontId::proportional(TEXT_SIZE);
        let label = elide_middle(&painter, &row.label, &font, right - left);
        let whole = (label != row.label).then_some(&row.label);
        let position = pos2(left, rect.center().y);
        painter.text(position, Align2::LEFT_CENTER, label, font, ink);
        if let Some(hint) = row.hint.as_ref().or(whole) {
            with_tooltip(entry.response.clone(), spell_controls_in_lines(hint));
        }
    }

    /// Say at the right how far a branch is from its upstream, or how many branches a group has.
    /// Returns what is left of that.
    fn paint_remark(&self, ui: &Ui, entry: &Entry, row: &Row) -> f32 {
        let right = entry.rect.right() - 10.0;
        let divergence = match &row.key {
            RowKey::Ref(name) => self.divergences.get(name).copied(),
            _ => None,
        };
        let count = row.count.map(|count| count.to_string());
        let Some(text) = divergence.and_then(divergence_text).or(count) else {
            return right;
        };
        let font = FontId::proportional(SMALL_TEXT_SIZE);
        let colour = self.theme.ink.dim;
        let galley = elided(ui.painter(), &text, font, colour, entry.rect.width() / 2.0);
        let corner = pos2(
            right - galley.size().x,
            entry.rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(corner, galley, colour);
        corner.x - 8.0
    }

    /// Draw the arrow of a header and the mark of a row. Returns where the label begins.
    fn paint_icons(&self, painter: &Painter, rect: Rect, row: &Row, ink: Color32) -> f32 {
        let mut left = rect.left() + indentation(row);
        if let Some(is_open) = row.is_open {
            let icon = if is_open { Icon::Open } else { Icon::Closed };
            let arrow = Rect::from_center_size(pos2(left + 2.0, rect.center().y), vec2(14.0, 14.0));
            icon.paint(painter, arrow, ink);
            left += ARROW;
        }
        if let Some(mark) = row.mark {
            let (icon, colour) = match mark {
                Mark::Chosen => (Icon::Check, ink),
                Mark::Broken => (Icon::Error, self.theme.ink.error),
            };
            let square =
                Rect::from_center_size(pos2(left + 8.0, rect.center().y), vec2(12.0, 12.0));
            icon.paint(painter, square, colour);
            left += 22.0;
        }
        left
    }
}

#[cfg(test)]
mod tests;
