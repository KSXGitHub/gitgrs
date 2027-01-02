use super::{
    cells::{Cell, Column, cells_in},
    legible::legible,
    order::Order,
};
use crate::bidi::{has_rtl, is_control, mirrored};
use egui::{
    Color32, FontId, Painter, Pos2, Vec2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2,
};
use gitgrs_highlight::{Colour, Span};
use gitgrs_settings::{DiffText, Preferences, TabWidth};
use std::ops::Range;

/// The sizes of fonts are those of a desktop with 96 dots per inch.
const POINTS_PER_TYPOGRAPHIC_POINT: f32 = 96.0 / 72.0;

/// The measures of text in cells of the same width.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Grid {
    pub(crate) font: FontId,
    /// The size of a cell.
    pub(crate) cell: Vec2,
    pub(crate) tab: TabWidth,
}

/// The colours of a line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Colouring<'line> {
    pub(crate) spans: &'line [Span],
    /// Of what the spans do not cover.
    pub(crate) ink: Color32,
    /// What the text is drawn on.
    pub(crate) behind: Color32,
}

/// Cells that are drawn together.
struct Run {
    bytes: Range<usize>,
    column: Column,
    kind: Kind,
    /// How many columns it takes up, if its letters are read from right to left.
    rtl_width: Option<usize>,
}

/// A line to draw.
#[derive(Clone, Copy, Debug)]
pub(super) struct Content<'line> {
    pub(super) text: &'line str,
    /// Where its cells are, if that is not the order of the text.
    pub(super) order: Option<&'line Order>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Letters,
    /// A letter that is two columns wide. Each is drawn on its own, because the font it
    /// comes from may make it wider or narrower.
    Wide,
    /// A letter that moves others or draws nothing. It is drawn as a sign, so that nobody
    /// can hide something behind it.
    Control,
    Blank,
}

impl Kind {
    fn of(text: &str, cell: Cell) -> Self {
        let rest = text.get(cell.start..).unwrap_or_default();
        match rest.chars().next() {
            Some('\t' | ' ') | None => Self::Blank,
            Some(letter) if letter.is_control() || is_control(letter) => Self::Control,
            Some(_) if cell.width > 1 => Self::Wide,
            Some(_) => Self::Letters,
        }
    }
}

/// The cells of some columns, in as few runs as possible.
fn runs(text: &str, tab: TabWidth, columns: Range<Column>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for cell in cells_in(text, tab, columns) {
        add_cell(&mut runs, text, cell, cell.column);
    }
    runs
}

/// Draw one more cell to the right of the others.
fn add_cell(runs: &mut Vec<Run>, text: &str, cell: Cell, column: Column) {
    let kind = Kind::of(text, cell);
    // A space between two words goes along with them.
    let is_joined = kind == Kind::Letters || text.get(cell.start..cell.end) == Some(" ");
    match runs.last_mut() {
        Some(Run {
            bytes,
            kind: Kind::Letters,
            rtl_width: None,
            ..
        }) if is_joined && bytes.end == cell.start => bytes.end = cell.end,
        _ if kind == Kind::Blank => {}
        _ => runs.push(Run {
            bytes: cell.start..cell.end,
            column,
            kind,
            rtl_width: None,
        }),
    }
}

/// The runs of a line whose cells are not in the order of its text.
fn ordered_runs(text: &str, order: &Order, columns: &Range<Column>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for placed in order.cells() {
        let (cell, column) = (placed.cell, placed.column);
        if !placed.is_rtl {
            add_cell(&mut runs, text, cell, column);
            continue;
        }
        let is_word = text.get(cell.start..cell.end).is_some_and(has_rtl);
        match runs.last_mut() {
            // Letters that are joined have to be drawn together.
            Some(Run {
                bytes,
                kind: Kind::Letters,
                rtl_width: Some(width),
                ..
            }) if is_word
                && bytes.start == cell.end
                && text.get(bytes.clone()).is_some_and(has_rtl) =>
            {
                bytes.start = cell.start;
                *width = width.saturating_add(cell.width);
            }
            _ => match Kind::of(text, cell) {
                Kind::Blank => {}
                kind => runs.push(Run {
                    bytes: cell.start..cell.end,
                    column,
                    kind,
                    rtl_width: Some(cell.width),
                }),
            },
        }
    }
    runs.retain(|run| {
        let width = run.rtl_width.unwrap_or(run.bytes.len());
        run.column < columns.end && run.column.plus(width) > columns.start
    });
    runs
}

pub(crate) fn colour(colour: Colour) -> Color32 {
    let [red, green, blue] = colour.0;
    Color32::from_rgb(red, green, blue)
}

impl Grid {
    /// What the preferences ask for.
    pub(crate) fn preferred(painter: &Painter, preferences: &Preferences, text: DiffText) -> Self {
        let size = preferences.interface.monospace_size.get();
        let size = size as f32 * POINTS_PER_TYPOGRAPHIC_POINT;
        Self::new(painter, size, text.tab_width)
    }

    pub(crate) fn new(painter: &Painter, size: f32, tab: TabWidth) -> Self {
        let font = FontId::monospace(size);
        // The width of many letters, so that what rounding does to one does not add up.
        let many = "0".repeat(100);
        let galley = painter.layout_no_wrap(many, font.clone(), Color32::WHITE);
        let cell = vec2(galley.size().x / 100.0, (size * 1.38).ceil());
        Self { font, cell, tab }
    }

    /// The height of a row in whole points.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a font size is bounded by the preferences"
    )]
    pub(crate) fn row_height(&self) -> u32 {
        self.cell.y as u32
    }

    pub(crate) fn width(&self, columns: usize) -> f32 {
        self.cell.x * columns as f32
    }

    /// How far a column is from the first one.
    pub(super) fn left_of(&self, column: Column) -> f32 {
        self.width(column.0)
    }

    /// Draw some columns of a line, whose first column is at `origin`.
    pub(super) fn paint(
        &self,
        painter: &Painter,
        origin: Pos2,
        content: Content<'_>,
        columns: Range<Column>,
        colouring: Colouring<'_>,
    ) {
        let text = content.text;
        let runs = match content.order {
            Some(order) => ordered_runs(text, order, &columns),
            None => runs(text, self.tab, columns),
        };
        for run in runs {
            let position = origin + vec2(self.left_of(run.column), 0.0);
            let part = text.get(run.bytes.clone()).unwrap_or_default();
            let job = self.job(&run, part, colouring);
            let galley = painter.layout_job(job);
            // Another font may have another height.
            let down = (self.cell.y - galley.size().y) / 2.0;
            // A word whose letters are narrower than a cell begins at the right.
            let right = match run.rtl_width {
                Some(width) => self.width(width) - galley.size().x,
                None => 0.0,
            };
            painter.galley(position + vec2(right, down), galley, colouring.ink);
        }
    }

    /// What is drawn for a run.
    fn job(&self, run: &Run, part: &str, colouring: Colouring<'_>) -> LayoutJob {
        if run.kind == Kind::Control {
            let sign = format!("{:X}", part.chars().next().map(u32::from).unwrap_or(0));
            let font = FontId::monospace(self.font.size * 0.5);
            return LayoutJob::simple_singleline(sign, font, Color32::from_rgb(230, 97, 0));
        }
        let job = self.coloured(part, run.bytes.clone(), colouring);
        let mirrored: String = part.chars().map(mirrored).collect();
        if run.rtl_width.is_none() || has_rtl(part) || mirrored == part {
            return job;
        }
        let format = job.sections.first().map(|section| section.format.clone());
        let mut job = LayoutJob::default();
        job.append(&mirrored, 0.0, format.unwrap_or_default());
        job
    }

    /// A part of a line in the colours of its syntax.
    fn coloured(&self, part: &str, bytes: Range<usize>, colouring: Colouring<'_>) -> LayoutJob {
        let mut job = LayoutJob {
            wrap: TextWrapping::no_max_width(),
            break_on_newline: false,
            ..LayoutJob::default()
        };
        let plain = TextFormat::simple(self.font.clone(), colouring.ink);
        let mut end = 0_usize;
        let mut done = 0_usize;
        for span in colouring.spans {
            let start = end;
            end = end.saturating_add(span.length as usize);
            if end <= bytes.start {
                continue;
            }
            if start >= bytes.end {
                break;
            }
            let to = end.min(bytes.end).saturating_sub(bytes.start);
            let format = TextFormat {
                color: legible(colour(span.colour), colouring.behind),
                italics: span.is_italic,
                ..plain.clone()
            };
            if let Some(text) = part.get(done..to) {
                job.append(text, 0.0, format);
                done = to;
            }
        }
        job.append(part.get(done..).unwrap_or_default(), 0.0, plain);
        job
    }
}

#[cfg(test)]
mod tests;
