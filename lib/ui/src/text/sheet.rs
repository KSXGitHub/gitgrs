use super::{
    Grid, RowStyle,
    cells::{Column, byte_at, column_of, end_column},
    grid::{Colouring, Content},
    measures::Part,
    order::Order,
};
use crate::{bidi::Base, theme::Theme};
use egui::{Align2, Color32, FontId, Painter, Rect, Stroke, pos2, vec2};
use gitgrs_highlight::Span;
use gitgrs_settings::TabWidth;
use std::{borrow::Cow, ops::Range};

/// A line on screen: a row, or a part of one that is broken up.
pub(super) struct Line<'text> {
    pub(super) text: &'text str,
    /// Where it starts in the row.
    pub(super) start: usize,
    /// Whether the row ends with it.
    is_last: bool,
    /// Where its cells are, if that is not the order of the text.
    pub(super) order: Option<Order>,
}

impl<'text> Line<'text> {
    pub(super) fn new(row: &'text str, part: &Part, tab: TabWidth, base: Base) -> Option<Self> {
        let text = part.of(row)?;
        let start = part.bytes.as_ref()?.start;
        let bytes = start..start.saturating_add(text.len());
        Some(Self {
            text,
            start,
            is_last: part.is_last(),
            order: Order::new(row, bytes, tab, base),
        })
    }
}

/// The spans of a row without what comes before one of its bytes.
fn spans_from(spans: &[Span], start: usize) -> Cow<'_, [Span]> {
    if start == 0 {
        return spans.into();
    }
    let mut skipped = start;
    let rest = spans.iter().filter_map(|span| {
        let length = span.length as usize;
        let cut = skipped.min(length);
        skipped = skipped.saturating_sub(cut);
        let length = u32::try_from(length.saturating_sub(cut)).ok()?;
        (length > 0).then_some(Span { length, ..*span })
    });
    rest.collect()
}

/// Where the lines of an area are drawn.
pub(super) struct Sheet<'frame> {
    pub(super) painter: Painter,
    /// Where the first column is, which may be out of sight.
    pub(super) left: f32,
    /// How much is out of sight at the left.
    pub(super) scrolled: f32,
    pub(super) grid: &'frame Grid,
    pub(super) theme: &'frame Theme,
}

impl Sheet<'_> {
    pub(super) fn paint(
        &self,
        top: f32,
        line: &Line<'_>,
        style: &RowStyle<'_>,
        selected: Option<Range<usize>>,
    ) {
        if let Some((part, colour)) = &style.part {
            self.mark(top, line, part, *colour);
        }
        if let Some(selected) = selected {
            let colour = self.theme.surface.accent.gamma_multiply(0.7);
            self.mark(top, line, &selected, colour);
        }
        let origin = pos2(self.left, top);
        let part = style.part.as_ref().map(|(_, colour)| *colour);
        let colouring = Colouring {
            spans: &spans_from(&style.spans, line.start),
            ink: style.ink,
            behind: part.or(style.fill).unwrap_or(self.theme.surface.content),
        };
        self.grid.paint(
            &self.painter,
            origin,
            Content {
                text: line.text,
                order: line.order.as_ref(),
            },
            self.shown_columns(),
            colouring,
        );
        if !style.underlined.is_empty() {
            let shown = self.shown_bytes(line);
            let underlined = style.underlined.iter();
            let is_shown = |part: &&Range<usize>| {
                let is_near = part.start < shown.end && part.end > shown.start;
                is_near || line.order.is_some()
            };
            underlined
                .filter(is_shown)
                .for_each(|part| self.underline(top, line, part, style.ink));
        }
        if let Some(remark) = style.remark.as_ref().filter(|_| line.is_last) {
            self.remark(top, line, remark);
        }
    }

    /// The columns that are on screen.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a cast of a float saturates"
    )]
    fn shown_columns(&self) -> Range<Column> {
        let first = self.scrolled / self.grid.cell.x;
        let last = (self.painter.clip_rect().right() - self.left) / self.grid.cell.x;
        Column(first as usize)..Column(last.ceil() as usize)
    }

    /// The bytes of the row that are on screen.
    fn shown_bytes(&self, line: &Line<'_>) -> Range<usize> {
        let columns = self.shown_columns();
        let byte = |column: Column| {
            let byte = byte_at(line.text, self.grid.tab, column.0 as f32);
            line.start.saturating_add(byte)
        };
        byte(columns.start)..byte(columns.end)
    }

    /// Put a colour behind some bytes of the row.
    fn mark(&self, top: f32, line: &Line<'_>, bytes: &Range<usize>, colour: Color32) {
        for part in self.places_of(top, line, bytes) {
            self.painter.rect_filled(part, 0.0, colour);
        }
    }

    fn underline(&self, top: f32, line: &Line<'_>, bytes: &Range<usize>, colour: Color32) {
        let parts = self.places_of(top, line, bytes).into_iter();
        for part in parts.filter(|part| part.width() > 0.0) {
            let stroke = Stroke::new(1.0, colour.gamma_multiply(0.7));
            self.painter
                .hline(part.x_range(), part.bottom() - 2.0, stroke);
        }
    }

    /// Where some bytes of the row are in a line. They are not beside each other if some of
    /// them are read from right to left and others are not.
    fn places_of(&self, top: f32, line: &Line<'_>, bytes: &Range<usize>) -> Vec<Rect> {
        let Some(order) = &line.order else {
            return vec![self.place_of(top, line, bytes)];
        };
        let within = |byte: usize| byte.saturating_sub(line.start).min(line.text.len());
        let columns = order.columns_of(&(within(bytes.start)..within(bytes.end)));
        let places = columns.into_iter().map(|columns| {
            let left = self.left + self.grid.left_of(columns.start);
            let right = self.left + self.grid.left_of(columns.end);
            Rect::from_min_max(pos2(left, top), pos2(right, top + self.grid.cell.y))
        });
        places.collect()
    }

    /// Where some bytes of the row are in a line.
    fn place_of(&self, top: f32, line: &Line<'_>, bytes: &Range<usize>) -> Rect {
        let limit = self.shown_columns().end;
        let left_of = |byte: usize| {
            let byte = byte.saturating_sub(line.start).min(line.text.len());
            self.left
                + self
                    .grid
                    .left_of(column_of(line.text, self.grid.tab, byte, limit))
        };
        let corner = pos2(left_of(bytes.start), top);
        let size = vec2(left_of(bytes.end) - corner.x, self.grid.cell.y);
        Rect::from_min_size(corner, size)
    }

    fn remark(&self, top: f32, line: &Line<'_>, remark: &str) {
        let limit = self.shown_columns().end;
        let Some(end) = end_column(line.text, self.grid.tab, limit) else {
            return;
        };
        let position = pos2(
            self.left + self.grid.left_of(end.plus(1)),
            top + self.grid.cell.y / 2.0,
        );
        let font = FontId::proportional(self.grid.font.size * 0.85);
        let colour = self.theme.ink.dim;
        self.painter
            .text(position, Align2::LEFT_CENTER, remark, font, colour);
    }
}
