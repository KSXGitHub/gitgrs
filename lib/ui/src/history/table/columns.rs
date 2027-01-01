//! Where the columns of the list of commits are.

use super::PADDING;
use crate::{
    theme::{SMALL_TEXT_SIZE, Theme},
    widget::line,
};
use egui::{CursorIcon, FontId, Id, Rect, Sense, Stroke, Ui};
use gitgrs_settings::Column;
use std::{collections::HashMap, ops::Range};

/// What the subject is at least given before another column is left out.
const SUBJECT_MINIMUM: f32 = 300.0;
const NARROWEST: f32 = 40.0;
const TITLES_HEIGHT: f32 = 26.0;
/// How far from the edge of a column the pointer can take hold of it.
const GRIP: f32 = 4.0;

/// The widths that the user has given to columns.
#[derive(Default)]
pub(super) struct Widths(HashMap<Column, f32>);

/// A column, and where it is in points from the left.
pub(super) type Place = (Column, Range<f32>);

pub(crate) fn column_title(column: Column) -> &'static str {
    match column {
        Column::Id => "ID",
        Column::Subject => "Subject",
        Column::Author => "Author",
        Column::AuthorName => "Author name",
        Column::AuthorEmail => "Author e-mail",
        Column::AuthorDate => "Author date",
        Column::Committer => "Committer",
        Column::CommitterName => "Committer name",
        Column::CommitterEmail => "Committer e-mail",
        Column::CommitterDate => "Committer date",
    }
}

fn initial_width(column: Column) -> f32 {
    match column {
        Column::Subject => SUBJECT_MINIMUM,
        Column::Id => 90.0,
        Column::AuthorName | Column::CommitterName => 170.0,
        Column::AuthorDate | Column::CommitterDate => 150.0,
        Column::AuthorEmail | Column::CommitterEmail => 230.0,
        Column::Author | Column::Committer => 330.0,
    }
}

impl Widths {
    fn of(&self, column: Column) -> f32 {
        let chosen = self.0.get(&column).copied();
        chosen.unwrap_or_else(|| initial_width(column))
    }

    /// Where each column goes. The last ones are left out if there is no room, and the subject
    /// gets what the others leave, or the last column without a subject.
    pub(super) fn arrange(&self, columns: &[Column], width: f32) -> Vec<Place> {
        let mut kept: Vec<Column> = Vec::new();
        let mut used = 0.0;
        for &column in columns {
            let needed = self.of(column);
            if kept.is_empty() || used + needed <= width || column == Column::Subject {
                used += needed;
                kept.push(column);
            }
        }
        let has_subject = kept.contains(&Column::Subject);
        let elastic = has_subject.then_some(Column::Subject);
        let elastic = elastic.or_else(|| kept.last().copied());
        let mut left = 0.0;
        let place = |column: Column| {
            let start = left;
            left += if Some(column) == elastic {
                (self.of(column) + width - used).max(NARROWEST)
            } else {
                self.of(column)
            };
            (column, start..left)
        };
        kept.into_iter().map(place).collect()
    }

    /// Draw the names of the columns, between which the pointer can move the edges. Returns what
    /// they leave of the list.
    pub(super) fn show_titles(
        &mut self,
        ui: &Ui,
        rect: Rect,
        columns: &[Place],
        theme: &Theme,
    ) -> Rect {
        let (titles, rest) = rect.split_top_bottom_at_y(rect.top() + TITLES_HEIGHT);
        let painter = ui.painter_at(titles);
        painter.rect_filled(titles, 0.0, theme.surface.pane);
        let font = FontId::proportional(SMALL_TEXT_SIZE);
        for (column, range) in columns {
            let left = rect.left() + range.start + PADDING;
            let right = rect.left() + range.end;
            let cell = Rect::from_x_y_ranges(left..=right, titles.y_range());
            let title = column_title(*column);
            line(&painter, cell, title, font.clone(), theme.ink.dim);
        }
        let stroke = Stroke::new(1.0, theme.surface.border);
        painter.hline(titles.x_range(), titles.bottom() - 0.5, stroke);
        self.move_edges(ui, titles, columns, stroke);
        rest
    }

    /// Draw the edges between the columns, and change what is beside one that the pointer moves.
    /// The subject gets what the others leave, so that it is always the other column that changes.
    /// It gets no more than what leaves every column its place, since one without a place has no
    /// edge to drag back.
    fn move_edges(&mut self, ui: &Ui, titles: Rect, columns: &[Place], stroke: Stroke) {
        let used: f32 = columns.iter().map(|(column, _)| self.of(*column)).sum();
        let spare = (titles.width() - used).max(0.0);
        let mut is_after_subject = false;
        for (index, (left, right)) in columns.iter().zip(columns.iter().skip(1)).enumerate() {
            is_after_subject |= left.0 == Column::Subject;
            let edge = titles.left() + left.1.end;
            ui.painter()
                .vline(edge, titles.y_range().shrink(6.0), stroke);
            let grip = titles.with_min_x(edge - GRIP).with_max_x(edge + GRIP);
            let id = Id::unique("column edge").with(index);
            let response = ui.interact(grip, id, Sense::drag());
            let moved = response.drag_delta().x;
            response.on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
            if moved != 0.0 {
                let (column, moved) = if is_after_subject {
                    (right.0, -moved)
                } else {
                    (left.0, moved)
                };
                let width = self.of(column) + moved.min(spare);
                self.0.insert(column, width.max(NARROWEST));
            }
        }
    }
}

#[cfg(test)]
mod tests;
