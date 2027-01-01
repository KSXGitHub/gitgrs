use super::{AreaStyle, Grid, RowStyle, TextRows};
use crate::{repository::links::MessageLinks, syntax::Syntax, theme::Theme};
use egui::{Align2, Painter, Rect, Stroke, pos2};
use gitgrs_diff::{Line, Text};
use gitgrs_highlight::{Colour, Span};
use std::{borrow::Cow, sync::Arc};

/// The lines of a text.
pub(crate) struct PlainRows(pub(crate) Text);

impl TextRows for PlainRows {
    fn count(&self) -> usize {
        Line(self.0.line_count()).index()
    }

    fn text(&self, row: usize) -> Cow<'_, str> {
        let line = u32::try_from(row).map(Line).unwrap_or_default();
        String::from_utf8_lossy(self.0.line(line).0)
    }
}

/// A text with links in it.
pub(crate) struct ProseStyle<'frame> {
    pub(crate) rows: &'frame PlainRows,
    pub(crate) links: &'frame MessageLinks,
    pub(crate) theme: &'frame Theme,
}

impl AreaStyle for ProseStyle<'_> {
    fn row(&self, row: usize) -> RowStyle<'_> {
        let text = self.rows.text(row);
        let span = |length: usize, colour: egui::Color32| {
            let [red, green, blue, _] = colour.to_array();
            Span {
                length: u32::try_from(length).unwrap_or(u32::MAX),
                colour: Colour([red, green, blue]),
                is_bold: false,
                is_italic: false,
            }
        };
        let ink = &self.theme.ink;
        let mut end = 0;
        let mut spans = Vec::new();
        for link in self.links.find(&text) {
            let between = link.range.start.saturating_sub(end);
            spans.push(span(between, ink.text));
            let colour = self.links.colour(&link).unwrap_or(ink.link);
            spans.push(span(link.range.len(), colour));
            end = link.range.end;
        }
        RowStyle {
            spans: spans.into(),
            ..RowStyle::plain(ink.text)
        }
    }

    fn link_at(&self, row: usize, byte: usize) -> Option<String> {
        let text = self.rows.text(row);
        let mut links = self.links.find(&text).into_iter();
        let link = links.find(|link| link.range.contains(&byte))?;
        Some(link.target)
    }
}

/// The content of a file, with a number beside each line.
pub(crate) struct CodeStyle<'frame> {
    pub(crate) syntax: &'frame Syntax,
    pub(crate) line_count: usize,
    pub(crate) theme: &'frame Theme,
}

impl AreaStyle for CodeStyle<'_> {
    fn row(&self, row: usize) -> RowStyle<'_> {
        RowStyle {
            spans: self.syntax.line(row).into(),
            ..RowStyle::plain(self.theme.ink.text)
        }
    }

    fn gutter(&self, grid: &Grid) -> f32 {
        let digits = self.line_count.to_string().len().max(3);
        grid.width(digits.saturating_add(2))
    }

    fn paint_gutter(&self, painter: &Painter, rect: Rect, row: usize, grid: &Grid) {
        let colours = &self.theme.diff;
        painter.rect_filled(rect, 0.0, colours.gutter);
        let position = pos2(rect.right() - grid.cell.x, rect.center().y);
        let number = row.saturating_add(1);
        let font = grid.font.clone();
        painter.text(
            position,
            Align2::RIGHT_CENTER,
            number,
            font,
            colours.gutter_text,
        );
        let stroke = Stroke::new(1.0, self.theme.surface.border);
        painter.vline(rect.right() - 0.5, rect.y_range(), stroke);
    }
}

/// A text area for the lines of a text.
pub(crate) fn plain_area(text: Text) -> (Arc<PlainRows>, super::TextArea) {
    let rows = Arc::new(PlainRows(text));
    let area = super::TextArea::new(Arc::clone(&rows) as Arc<_>);
    (rows, area)
}
