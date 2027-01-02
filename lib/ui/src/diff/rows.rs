use super::content::TextDiff;
use crate::{
    icon::Icon,
    syntax::Syntax,
    text::{AreaStyle, Grid, RowIndex, RowStyle, TextRows},
    theme::Theme,
};
use egui::{Align2, Color32, Painter, Rect, Stroke, Vec2, pos2};
use gitgrs_diff::{Arrangement, Ending, Folding, Layout, Line, Row, Version, changed_part};
use gitgrs_highlight::Span;
use gitgrs_text::hidden_difference;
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

/// A line before and after a change.
struct Replaced<'rows> {
    /// Which of them a row shows.
    version: Version,
    old: Cow<'rows, str>,
    new: Cow<'rows, str>,
}

/// The first row of some unchanged lines that can be hidden.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Fold {
    /// The index of the block after them.
    pub(crate) block: usize,
    /// How many lines follow the first.
    rest: u32,
    is_open: bool,
}

impl Fold {
    fn icon(self) -> Icon {
        if self.is_open {
            Icon::Open
        } else {
            Icon::Closed
        }
    }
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
    pub(crate) fn new(diff: Arc<TextDiff>, side: Side, folding: Option<Folding<'_>>) -> Self {
        let arrangement = match side {
            Side::Both => Arrangement::Unified,
            Side::Only(_) => Arrangement::Split,
        };
        Self {
            layout: diff.layout(arrangement, folding),
            diff,
            side,
        }
    }

    pub(crate) fn row(&self, row: RowIndex) -> Option<Row> {
        self.layout.row(row.0)
    }

    pub(crate) fn diff(&self) -> &TextDiff {
        &self.diff
    }

    /// The line that a row shows, if it was added or removed.
    pub(crate) fn changed_line(&self, row: RowIndex) -> Option<(Version, Line)> {
        let is_changed = matches!(self.row(row), Some(Row::Changed { .. }));
        self.line_in(row, self.side).filter(|_| is_changed)
    }

    /// The first row of a block.
    pub(crate) fn row_of(&self, block: usize) -> Option<RowIndex> {
        self.layout.row_of(block).map(RowIndex)
    }

    pub(crate) fn fold(&self, row: RowIndex) -> Option<Fold> {
        let Row::Fold {
            block, old, lines, ..
        } = self.layout.row(row.0)?
        else {
            return None;
        };
        let next = self.row(row.next());
        let second = old.plus(1);
        let is_open = matches!(next, Some(Row::Unchanged { old, .. }) if old == second);
        Some(Fold {
            block,
            rest: lines.saturating_sub(1),
            is_open,
        })
    }

    /// The line that a row of some column shows.
    fn line_in(&self, row: RowIndex, side: Side) -> Option<(Version, Line)> {
        let (old, new) = match self.layout.row(row.0)? {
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

    fn text_in(&self, row: RowIndex, side: Side) -> Cow<'_, str> {
        if let Some(Row::Header(hunk)) = self.layout.row(row.0) {
            let hunk = self.diff.hunks.get(hunk);
            return hunk
                .map(|hunk| self.diff.header(hunk))
                .unwrap_or_default()
                .into();
        }
        let Some((version, line)) = self.line_in(row, side) else {
            return Cow::default();
        };
        self.diff.line_text(version, line)
    }

    /// How many digits the longest line number has.
    fn digits(&self) -> usize {
        let count = self.diff.old.line_count().max(self.diff.new.line_count());
        count.to_string().len().max(3)
    }

    /// What a changed line says, and the line in the other version that it took the place of.
    fn counterparts(&self, row: RowIndex) -> Option<Replaced<'_>> {
        let (version, line) = self.line_in(row, self.side)?;
        let Row::Changed { block, .. } = self.layout.row(row.0)? else {
            return None;
        };
        let block = self.diff.blocks.get(block)?;
        // Lines can only be told apart one by one if there are as many on both sides.
        if block.old.len() != block.new.len() {
            return None;
        }
        let of = |version, line: Option<Line>| Some(self.diff.line_text(version, line?));
        let offset = match version {
            Version::Old => line.0.checked_sub(block.old.start.0)?,
            Version::New => line.0.checked_sub(block.new.start.0)?,
        };
        Some(Replaced {
            version,
            old: of(Version::Old, block.old.at(offset))?,
            new: of(Version::New, block.new.at(offset))?,
        })
    }

    /// The bytes of a changed line that differ from the line it took the place of.
    fn part(&self, row: RowIndex) -> Option<std::ops::Range<usize>> {
        let Replaced { version, old, new } = self.counterparts(row)?;
        let (old, new) = changed_part(&old, &new)?;
        Some(match version {
            Version::Old => old,
            Version::New => new,
        })
    }

    /// What is different about a changed line that looks like the one it took the place of.
    fn hidden_difference(&self, row: RowIndex) -> Option<String> {
        let Replaced { version, old, new } = self.counterparts(row)?;
        match version {
            Version::Old => hidden_difference(&old, &new),
            Version::New => hidden_difference(&new, &old),
        }
    }
}

impl TextRows for DiffRows {
    fn count(&self) -> usize {
        self.layout.row_count()
    }

    fn text(&self, row: RowIndex) -> Cow<'_, str> {
        self.text_in(row, self.side)
    }

    fn has_line(&self, row: RowIndex) -> bool {
        matches!(self.row(row), Some(Row::Header(_))) || self.line_in(row, self.side).is_some()
    }

    fn neighbour(&self, row: RowIndex) -> Option<Cow<'_, str>> {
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
    /// The block that the keyboard is at.
    pub(crate) current: Option<usize>,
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
    fn fate(&self, row: RowIndex) -> Fate {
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

    fn is_row_selected(&self, row: RowIndex) -> bool {
        let line = self.rows.changed_line(row);
        line.is_some_and(|(version, line)| (self.is_selected)(version, line))
    }

    fn fill(&self, row: RowIndex) -> Option<Color32> {
        let colours = &self.theme.diff;
        match self.fate(row) {
            Fate::Header => Some(colours.header),
            Fate::Kept => None,
            Fate::Absent => Some(colours.gutter),
            Fate::Added | Fate::Removed if self.is_row_selected(row) => {
                Some(self.theme.surface.accent)
            }
            Fate::Added => Some(colours.added),
            Fate::Removed => Some(colours.removed),
        }
    }

    /// Something to know about the end of a changed line.
    fn remark(&self, row: RowIndex) -> Option<Cow<'static, str>> {
        if let Some(fold) = self.rows.fold(row).filter(|fold| !fold.is_open) {
            return Some(match fold.rest {
                1 => "… and another line".into(),
                rest => format!("… and {rest} more lines").into(),
            });
        }
        let (version, line) = self.rows.line_in(row, self.rows.side)?;
        let (_, ending) = self.rows.diff.text(version).line(line);
        let is_changed = matches!(self.fate(row), Fate::Added | Fate::Removed);
        match ending {
            Ending::Missing => Some("no newline at the end".into()),
            Ending::CrLf if is_changed => Some("CRLF".into()),
            Ending::CrLf | Ending::Lf => self.rows.hidden_difference(row).map(Cow::Owned),
        }
    }
}

impl AreaStyle for DiffStyle<'_> {
    fn row(&self, row: RowIndex) -> RowStyle<'_> {
        if self.is_row_selected(row) {
            return RowStyle {
                fill: self.fill(row),
                remark: self.remark(row),
                ..RowStyle::plain(self.theme.ink.on_accent)
            };
        }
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
            underlined: Vec::new(),
            remark: self.remark(row),
        }
    }

    fn is_button(&self, row: RowIndex) -> bool {
        self.rows.fold(row).is_some()
    }

    fn gutter(&self, grid: &Grid) -> f32 {
        let numbers = match self.rows.side {
            Side::Both => 2,
            Side::Only(_) => 1,
        };
        let columns = self.rows.digits().saturating_add(1).saturating_mul(numbers);
        grid.width(columns.saturating_add(2))
    }

    fn paint_gutter(&self, painter: &Painter, rect: Rect, row: RowIndex, grid: &Grid) {
        painter.rect_filled(rect, 0.0, self.theme.diff.gutter);
        self.paint_numbers(painter, rect, row, grid);
        self.paint_sign(painter, rect, row, grid);
        if let Some(Row::Changed { block, .. }) = self.rows.row(row)
            && self.current == Some(block)
        {
            let mark = rect.with_max_x(rect.left() + 3.0);
            painter.rect_filled(mark, 0.0, self.theme.ink.link);
        }
        let stroke = Stroke::new(1.0, self.theme.surface.border);
        painter.vline(rect.right() - 0.5, rect.y_range(), stroke);
    }
}

/// The parts of the gutter.
impl DiffStyle<'_> {
    fn paint_numbers(&self, painter: &Painter, rect: Rect, row: RowIndex, grid: &Grid) {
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
            let (font, colour) = (grid.font.clone(), self.theme.diff.gutter_text);
            painter.text(position, Align2::RIGHT_CENTER, text, font, colour);
            right += width;
        }
    }

    /// Draw what happened to the line, or the button that shows what is hidden after it.
    fn paint_sign(&self, painter: &Painter, rect: Rect, row: RowIndex, grid: &Grid) {
        let colours = &self.theme.diff;
        let middle = pos2(rect.right() - grid.cell.x, rect.center().y);
        let (sign, colour) = match self.fate(row) {
            Fate::Added => ("+", colours.added_count),
            Fate::Removed => ("-", colours.removed_count),
            Fate::Header | Fate::Absent => return,
            Fate::Kept => {
                if let Some(fold) = self.rows.fold(row) {
                    let size = Vec2::splat(grid.cell.x * 1.5);
                    let square = Rect::from_center_size(middle, size);
                    fold.icon().paint(painter, square, colours.gutter_text);
                }
                return;
            }
        };
        let font = grid.font.clone();
        painter.text(middle, Align2::CENTER_CENTER, sign, font, colour);
    }
}

#[cfg(test)]
mod tests;
