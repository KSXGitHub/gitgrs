pub(crate) use columns::column_title;

use super::{
    graph::{LANE_WIDTH, lanes_in_use, paint_dot, paint_lines},
    label::{Label, Labels, show_labels},
};
use crate::{
    date,
    list::{Entry, List, ListAction},
    scroll::Scroll,
    theme::{ROW_HEIGHT, TEXT_SIZE, Theme},
    widget::{inside, line},
};
use columns::Widths;
use egui::{Color32, FontId, Id, Rect, Response, Ui};
use gitgrs_git::CommitSummary;
use gitgrs_history::{GraphRow, History};
use gitgrs_settings::Column;
use gitgrs_viewport::Rows;
use std::collections::BTreeSet;

mod columns;

const PADDING: f32 = 6.0;
/// How many seconds pass until the dates are written again.
const DATE_PRECISION: f32 = 30.0;

/// The list of commits with its graph.
#[derive(Default)]
pub(crate) struct CommitTable {
    pub(crate) scroll: Scroll,
    pub(crate) labels: Labels,
    widths: Widths,
}

/// What the table shows.
pub(crate) struct Contents<'frame> {
    pub(crate) history: &'frame History,
    pub(crate) columns: &'frame [Column],
    /// Whether the names of the columns are above the list.
    pub(crate) has_titles: bool,
    pub(crate) selected: Option<usize>,
    /// The rows that a search has found.
    pub(crate) found: &'frame BTreeSet<usize>,
    /// The current time, in seconds since 1970.
    pub(crate) now: i64,
    pub(crate) theme: &'frame Theme,
}

/// A row or a label that the pointer is over, for the one who draws its menu.
pub(crate) enum Target<'frame> {
    Commit(&'frame CommitSummary),
    Label(&'frame Label),
}

fn is_date(column: Column) -> bool {
    matches!(column, Column::AuthorDate | Column::CommitterDate)
}

fn text(column: Column, commit: &CommitSummary, now: i64) -> String {
    match column {
        Column::Id => commit.id.to_string().chars().take(10).collect(),
        Column::Subject => commit.subject.to_string(),
        Column::Author => commit.author.to_string(),
        Column::AuthorName => commit.author.name.to_string(),
        Column::AuthorEmail => commit.author.email.to_string(),
        Column::AuthorDate => date::describe(commit.authored, now),
        Column::Committer => commit.committer.to_string(),
        Column::CommitterName => commit.committer.name.to_string(),
        Column::CommitterEmail => commit.committer.email.to_string(),
        Column::CommitterDate => date::describe(commit.committed, now),
    }
}

impl CommitTable {
    pub(crate) fn new(labels: Labels) -> Self {
        Self {
            labels,
            ..Self::default()
        }
    }

    pub(crate) fn rows(history: &History) -> Rows {
        Rows {
            count: history.row_count(),
            height: ROW_HEIGHT,
        }
    }

    /// Draw the list. `menu` is called for everything that can have a menu of its own.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        contents: &Contents<'_>,
        mut menu: impl FnMut(Target<'_>, &Response),
    ) -> ListAction {
        let columns = self.widths.arrange(contents.columns, rect.width());
        let rect = if contents.has_titles {
            let widths = &mut self.widths;
            widths.show_titles(ui, rect, &columns, contents.theme)
        } else {
            rect
        };
        if contents.columns.iter().copied().any(is_date) {
            ui.ctx().request_repaint_after_secs(DATE_PRECISION);
        }
        let list = List {
            id: Id::unique("commits"),
            rect,
            rows: Self::rows(contents.history),
            selected: contents.selected,
            theme: contents.theme,
        };
        let ui = &inside(ui, rect);
        let mut graph = GraphWindow::default();
        list.show(ui, &mut self.scroll, |ui, entry| {
            graph.load(contents.history, entry.index, list.rows_on_screen());
            let Some(commit) = contents.history.commit(entry.index) else {
                return;
            };
            entry.describe(&commit.subject);
            contents.paint_background(ui, entry);
            menu(Target::Commit(commit), &entry.response);
            for (column, range) in &columns {
                let left = rect.left() + range.start + PADDING;
                let right = rect.left() + range.end;
                let cell = Rect::from_x_y_ranges(left..=right, entry.rect.y_range());
                if *column == Column::Subject {
                    let cell = graph.paint(ui, cell, entry.index);
                    let rest = contents.paint_labels(
                        ui,
                        cell,
                        entry,
                        labels_of(&self.labels, commit),
                        &mut menu,
                    );
                    contents.paint_subject(ui, rest, entry, commit);
                } else {
                    contents.paint_text(ui, cell, entry, *column, commit);
                }
            }
        })
    }
}

fn labels_of<'labels>(labels: &'labels Labels, commit: &CommitSummary) -> &'labels [Label] {
    let labels = labels.get(&commit.id);
    labels.map(Vec::as_slice).unwrap_or_default()
}

fn font(column: Column) -> FontId {
    match column {
        Column::Id => FontId::monospace(12.0),
        _ => FontId::proportional(TEXT_SIZE),
    }
}

impl Contents<'_> {
    fn paint_background(&self, ui: &Ui, entry: &Entry) {
        let fill = if entry.is_selected {
            self.theme.surface.accent
        } else if self.found.contains(&entry.index) {
            self.theme.surface.selected
        } else if entry.response.hovered() {
            self.theme.surface.hovered
        } else {
            return;
        };
        ui.painter().rect_filled(entry.rect, 0.0, fill);
    }

    fn ink(&self, entry: &Entry, colour: Color32) -> Color32 {
        if entry.is_selected {
            self.theme.ink.on_accent
        } else {
            colour
        }
    }

    /// Draw the labels of a commit. Returns what they leave of the cell.
    fn paint_labels(
        &self,
        ui: &Ui,
        cell: Rect,
        entry: &Entry,
        labels: &[Label],
        menu: &mut impl FnMut(Target<'_>, &Response),
    ) -> Rect {
        let id = entry.response.id;
        let (left, responses) = show_labels(ui, cell, id, labels, self.theme);
        for (label, response) in responses {
            menu(Target::Label(label), &response);
        }
        cell.with_min_x(left + 2.0)
    }

    fn paint_text(
        &self,
        ui: &Ui,
        cell: Rect,
        entry: &Entry,
        column: Column,
        commit: &CommitSummary,
    ) {
        let colour = self.ink(entry, self.theme.ink.dim);
        let text = text(column, commit, self.now);
        line(ui.painter(), cell, &text, font(column), colour);
    }

    fn paint_subject(&self, ui: &Ui, cell: Rect, entry: &Entry, commit: &CommitSummary) {
        let colour = self.ink(entry, self.theme.ink.text);
        line(
            ui.painter(),
            cell,
            &commit.subject,
            font(Column::Subject),
            colour,
        );
    }
}

/// The graph of the rows on screen and of the one above them.
#[derive(Default)]
struct GraphWindow {
    first: usize,
    rows: Vec<GraphRow>,
}

impl GraphWindow {
    /// Work out the graph, the first time that a row is about to be drawn.
    fn load(&mut self, history: &History, row: usize, count: usize) {
        if self.rows.is_empty() {
            self.first = row.saturating_sub(1);
            let end = row.saturating_add(count);
            self.rows = history.graph(self.first..end);
        }
    }

    fn get(&self, row: usize) -> Option<&GraphRow> {
        self.rows.get(row.checked_sub(self.first)?)
    }

    /// Draw the graph of a row, and return what it leaves of the cell.
    fn paint(&self, ui: &Ui, cell: Rect, row: usize) -> Rect {
        let Some(graph) = self.get(row) else {
            return cell;
        };
        let painter = ui.painter_at(cell);
        let above = row.checked_sub(1).and_then(|above| self.get(above));
        if let Some(above) = above {
            let cell = cell.translate(egui::vec2(0.0, -cell.height()));
            paint_lines(&painter, cell, above);
        }
        paint_lines(&painter, cell, graph);
        paint_dot(&painter, cell, graph);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a graph that wide is out of the window"
        )]
        let width = lanes_in_use(above, graph) as f32 * LANE_WIDTH;
        cell.with_min_x((cell.left() + width + 4.0).min(cell.right()))
    }
}
