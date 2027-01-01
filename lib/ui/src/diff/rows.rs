use super::content::TextDiff;
use crate::{
    syntax::Syntax,
    text::{AreaStyle, Grid, RowStyle, TextRows},
    theme::Theme,
};
use egui::{Align2, Color32, Painter, Rect, Stroke, pos2};
use gitgrs_diff::{Arrangement, Ending, Layout, Line, Row, Version, changed_part};
use gitgrs_highlight::Span;
use std::{borrow::Cow, sync::Arc};

/// The rows of one column of a diff.
pub(crate) struct DiffRows {
    diff: Arc<TextDiff>,
    layout: Layout,
    side: Side,
}

/// What a column shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Side {
    /// The removed lines above the added ones.
    Both,
    /// One of two columns.
    Only(Version),
}

/// The colours of the syntax of both versions.
#[derive(Default)]
pub(crate) struct Colours {
    pub(crate) old: Syntax,
    pub(crate) new: Syntax,
}

impl Colours {
    fn line(&self, version: Version, line: Line) -> &[Span] {
        let syntax = match version {
            Version::Old => &self.old,
            Version::New => &self.new,
        };
        syntax.line(line.index())
    }
}

impl DiffRows {
    pub(crate) fn new(diff: Arc<TextDiff>, side: Side) -> Self {
        let arrangement = match side {
            Side::Both => Arrangement::Unified,
            Side::Only(_) => Arrangement::Split,
        };
        Self {
            layout: diff.layout(arrangement),
            diff,
            side,
        }
    }

    pub(crate) fn row(&self, row: usize) -> Option<Row> {
        self.layout.row(row)
    }

    /// The line that a row of some column shows.
    fn line_in(&self, row: usize, side: Side) -> Option<(Version, Line)> {
        let (old, new) = match self.layout.row(row)? {
            Row::Header(_) => return None,
            Row::Unchanged { old, new } | Row::Fold { old, new, .. } => (Some(old), Some(new)),
            Row::Changed { old, new, .. } => (old, new),
        };
        let old = old.map(|line| (Version::Old, line));
        let new = new.map(|line| (Version::New, line));
        match side {
            Side::Both => new.or(old),
            Side::Only(Version::Old) => old,
            Side::Only(Version::New) => new,
        }
    }

    fn text_in(&self, row: usize, side: Side) -> Cow<'_, str> {
        if let Some(Row::Header(hunk)) = self.layout.row(row) {
            let hunk = self.diff.hunks.get(hunk);
            return hunk.map(ToString::to_string).unwrap_or_default().into();
        }
        let Some((version, line)) = self.line_in(row, side) else {
            return Cow::default();
        };
        let (bytes, _) = self.diff.text(version).line(line);
        String::from_utf8_lossy(bytes)
    }

    /// How many digits the longest line number has.
    fn digits(&self) -> usize {
        let count = self.diff.old.line_count().max(self.diff.new.line_count());
        count.to_string().len().max(3)
    }

    /// The bytes of a changed line that differ from the line it took the place of.
    fn part(&self, row: usize) -> Option<std::ops::Range<usize>> {
        let (version, line) = self.line_in(row, self.side)?;
        let Row::Changed { block, .. } = self.layout.row(row)? else {
            return None;
        };
        let block = self.diff.blocks.get(block)?;
        // Lines can only be told apart one by one if there are as many on both sides.
        if block.old.len() != block.new.len() {
            return None;
        }
        let of = |version: Version, line: Option<Line>| {
            let (bytes, _) = self.diff.text(version).line(line?);
            Some(String::from_utf8_lossy(bytes))
        };
        let offset = match version {
            Version::Old => line.0.checked_sub(block.old.start.0)?,
            Version::New => line.0.checked_sub(block.new.start.0)?,
        };
        let old = of(Version::Old, block.old.at(offset))?;
        let new = of(Version::New, block.new.at(offset))?;
        let (old, new) = changed_part(&old, &new)?;
        Some(match version {
            Version::Old => old,
            Version::New => new,
        })
    }
}

impl TextRows for DiffRows {
    fn count(&self) -> usize {
        self.layout.row_count()
    }

    fn text(&self, row: usize) -> Cow<'_, str> {
        self.text_in(row, self.side)
    }

    fn neighbour(&self, row: usize) -> Option<Cow<'_, str>> {
        match self.side {
            Side::Both => None,
            Side::Only(Version::Old) => Some(self.text_in(row, Side::Only(Version::New))),
            Side::Only(Version::New) => Some(self.text_in(row, Side::Only(Version::Old))),
        }
    }
}

/// The colours and the line numbers of a diff.
pub(crate) struct DiffStyle<'frame> {
    pub(crate) rows: &'frame DiffRows,
    pub(crate) colours: &'frame Colours,
    pub(crate) theme: &'frame Theme,
    pub(crate) marks_parts: bool,
    /// The rows that the user has selected, if they can select any.
    pub(crate) is_selected: &'frame dyn Fn(Version, Line) -> bool,
}

/// What happened to a line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Fate {
    Header,
    Kept,
    Added,
    Removed,
    /// There is no line on this side.
    Absent,
}

impl DiffStyle<'_> {
    fn fate(&self, row: usize) -> Fate {
        match self.rows.row(row) {
            Some(Row::Header(_)) | None => Fate::Header,
            Some(Row::Unchanged { .. } | Row::Fold { .. }) => Fate::Kept,
            Some(Row::Changed { .. }) => match self.rows.line_in(row, self.rows.side) {
                Some((Version::Old, _)) => Fate::Removed,
                Some((Version::New, _)) => Fate::Added,
                None => Fate::Absent,
            },
        }
    }

    fn fill(&self, row: usize) -> Option<Color32> {
        let colours = &self.theme.diff;
        let line = self.rows.line_in(row, self.rows.side);
        match self.fate(row) {
            Fate::Header => Some(colours.header),
            Fate::Kept => None,
            Fate::Absent => Some(colours.gutter),
            Fate::Added | Fate::Removed
                if line.is_some_and(|(version, line)| (self.is_selected)(version, line)) =>
            {
                Some(self.theme.surface.accent)
            }
            Fate::Added => Some(colours.added),
            Fate::Removed => Some(colours.removed),
        }
    }

    /// Something to know about the end of a changed line.
    fn remark(&self, row: usize) -> Option<&'static str> {
        let (version, line) = self.rows.line_in(row, self.rows.side)?;
        let (_, ending) = self.rows.diff.text(version).line(line);
        let is_changed = matches!(self.fate(row), Fate::Added | Fate::Removed);
        match ending {
            Ending::Missing => Some("no newline at the end"),
            Ending::CrLf if is_changed => Some("CRLF"),
            Ending::CrLf | Ending::Lf => None,
        }
    }
}

impl AreaStyle for DiffStyle<'_> {
    fn row(&self, row: usize) -> RowStyle<'_> {
        let line = self.rows.line_in(row, self.rows.side);
        let colours = &self.theme.diff;
        let part_colour = match self.fate(row) {
            Fate::Added => Some(colours.added_part),
            Fate::Removed => Some(colours.removed_part),
            _ => None,
        };
        let part_colour = part_colour.filter(|_| self.marks_parts);
        RowStyle {
            ink: self.theme.ink.text,
            fill: self.fill(row),
            spans: line
                .map(|(version, line)| self.colours.line(version, line))
                .unwrap_or_default()
                .into(),
            part: part_colour.and_then(|colour| Some((self.rows.part(row)?, colour))),
            remark: self.remark(row),
        }
    }

    fn gutter(&self, grid: &Grid) -> f32 {
        let numbers = match self.rows.side {
            Side::Both => 2,
            Side::Only(_) => 1,
        };
        let columns = self.rows.digits().saturating_add(1).saturating_mul(numbers);
        grid.width(columns.saturating_add(2))
    }

    fn paint_gutter(&self, painter: &Painter, rect: Rect, row: usize, grid: &Grid) {
        let colours = &self.theme.diff;
        painter.rect_filled(rect, 0.0, colours.gutter);
        let fate = self.fate(row);
        let (old, new) = match self.rows.row(row) {
            Some(Row::Unchanged { old, new } | Row::Fold { old, new, .. }) => {
                (Some(old), Some(new))
            }
            Some(Row::Changed { old, new, .. }) => (old, new),
            Some(Row::Header(_)) | None => (None, None),
        };
        let numbers = match self.rows.side {
            Side::Both => vec![old, new],
            Side::Only(Version::Old) => vec![old],
            Side::Only(Version::New) => vec![new],
        };
        let width = grid.width(self.rows.digits().saturating_add(1));
        let mut right = rect.left() + width;
        for number in numbers {
            let text = match (fate, number) {
                (Fate::Header, _) => "…".to_owned(),
                (_, Some(line)) => line.number().to_string(),
                (_, None) => String::new(),
            };
            let position = pos2(right - grid.cell.x / 2.0, rect.center().y);
            let colour = colours.gutter_text;
            painter.text(
                position,
                Align2::RIGHT_CENTER,
                text,
                grid.font.clone(),
                colour,
            );
            right += width;
        }
        let (sign, colour) = match fate {
            Fate::Added => ("+", colours.added_count),
            Fate::Removed => ("-", colours.removed_count),
            Fate::Header | Fate::Kept | Fate::Absent => ("", colours.gutter_text),
        };
        let position = pos2(rect.right() - grid.cell.x, rect.center().y);
        painter.text(
            position,
            Align2::CENTER_CENTER,
            sign,
            grid.font.clone(),
            colour,
        );
        let stroke = Stroke::new(1.0, self.theme.surface.border);
        painter.vline(rect.right() - 0.5, rect.y_range(), stroke);
    }
}

#[cfg(test)]
mod tests;
