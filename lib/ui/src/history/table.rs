use super::{
    graph::{LANE_WIDTH, lanes_in_use, paint_dot, paint_lines},
    label::{Label, Labels, show_labels},
};
use crate::{
    date,
    list::{Entry, List, ListAction},
    scroll::Scroll,
    theme::{ROW_HEIGHT, SMALL_TEXT_SIZE, TEXT_SIZE, Theme},
    widget::{inside, line},
};
use egui::{Color32, FontId, Id, Rect, Response, Stroke, Ui};
use gitgrs_git::CommitSummary;
use gitgrs_history::{GraphRow, History};
use gitgrs_settings::Column;
use gitgrs_viewport::Rows;
use std::{collections::BTreeSet, ops::Range};

/// What a column is at least given before one of its neighbours is left out.
const SUBJECT_MINIMUM: f32 = 300.0;
const PADDING: f32 = 6.0;
const TITLES_HEIGHT: f32 = 26.0;

/// The list of commits with its graph.
#[derive(Default)]
pub(crate) struct CommitTable {
    pub(crate) scroll: Scroll,
    pub(crate) labels: Labels,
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

fn column_width(column: Column) -> f32 {
    match column {
        Column::Subject => SUBJECT_MINIMUM,
        Column::Id => 90.0,
        Column::AuthorName | Column::CommitterName => 170.0,
        Column::AuthorDate | Column::CommitterDate => 150.0,
        Column::AuthorEmail | Column::CommitterEmail => 230.0,
        Column::Author | Column::Committer => 330.0,
    }
}

/// Where each column goes. The last ones are left out if there is no room, and the subject
/// gets what is left over.
fn arrange(columns: &[Column], width: f32) -> Vec<(Column, Range<f32>)> {
    let mut kept = Vec::new();
    let mut used = 0.0;
    for &column in columns {
        let needed = column_width(column);
        if kept.is_empty() || used + needed <= width || column == Column::Subject {
            used += needed;
            kept.push(column);
        }
    }
    let spare = (width - used).max(0.0);
    let mut left = 0.0;
    let has_subject = kept.contains(&Column::Subject);
    let widen = |column| {
        if column == Column::Subject || !has_subject {
            spare
        } else {
            0.0
        }
    };
    let place = |column: Column| {
        let start = left;
        left += column_width(column) + widen(column);
        (column, start..left)
    };
    kept.into_iter().map(place).collect()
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
        let columns = arrange(contents.columns, rect.width());
        let rect = if contents.has_titles {
            paint_titles(ui, rect, &columns, contents.theme)
        } else {
            rect
        };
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
                    let colour = contents.ink(entry, contents.theme.ink.dim);
                    let text = text(*column, commit, contents.now);
                    line(ui.painter(), cell, &text, font(*column), colour);
                }
            }
        })
    }
}

fn labels_of<'labels>(labels: &'labels Labels, commit: &CommitSummary) -> &'labels [Label] {
    let labels = labels.get(&commit.id);
    labels.map(Vec::as_slice).unwrap_or_default()
}

/// Draw the names of the columns. Returns what they leave of the list.
fn paint_titles(ui: &Ui, rect: Rect, columns: &[(Column, Range<f32>)], theme: &Theme) -> Rect {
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
    rest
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

#[cfg(test)]
mod tests;
