pub(crate) use columns::column_title;

use super::{
    graph::{LANE_WIDTH, lanes_in_use, lanes_within, paint_dot, paint_end, paint_lines},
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
use gitgrs_history::{CommitRow, GraphRow, History};
use gitgrs_settings::Column;
use gitgrs_text::spell_controls;
use gitgrs_viewport::Rows;
use std::{collections::BTreeSet, fmt::Display, ops::Range};

mod columns;

const PADDING: f32 = 6.0;
/// What the graph leaves for the labels and the subject, unless that is more than half of the
/// column.
const ROOM_FOR_SUBJECT: f32 = 200.0;
/// How many seconds pass until the dates are written again.
const DATE_PRECISION: f32 = 30.0;

/// The list of commits with its graph.
#[derive(Default)]
pub(crate) struct CommitTable {
    pub(crate) scroll: Scroll,
    pub(crate) labels: Labels,
    widths: Widths,
}

pub(crate) struct Contents<'frame> {
    pub(crate) history: &'frame History,
    pub(crate) columns: &'frame [Column],
    /// Whether the names of the columns are above the list.
    pub(crate) has_titles: bool,
    pub(crate) selected: Option<CommitRow>,
    /// The rows that a search has found.
    pub(crate) found: &'frame BTreeSet<CommitRow>,
    /// The current time, in seconds since 1970.
    pub(crate) now: i64,
    pub(crate) theme: &'frame Theme,
}

/// What the user did to the table.
pub(crate) struct TableAction {
    /// The row that is selected now, if that is another one than before.
    pub(crate) selected: Option<CommitRow>,
    /// The row that was double-clicked, or selected when Enter was pressed.
    pub(crate) activated: Option<CommitRow>,
}

impl From<ListAction> for TableAction {
    fn from(action: ListAction) -> Self {
        Self {
            selected: action.selected.map(CommitRow),
            activated: action.activated.map(CommitRow),
        }
    }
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
    let spelled = |name: &dyn Display| spell_controls(&name.to_string()).into_owned();
    match column {
        Column::Id => commit.id.to_string().chars().take(10).collect(),
        Column::Subject => commit.subject.to_string(),
        Column::Author => spelled(&commit.author),
        Column::AuthorName => spelled(&commit.author.name),
        Column::AuthorEmail => spelled(&commit.author.email),
        Column::AuthorDate => date::describe(commit.authored, now),
        Column::Committer => spelled(&commit.committer),
        Column::CommitterName => spelled(&commit.committer.name),
        Column::CommitterEmail => spelled(&commit.committer.email),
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
    ) -> TableAction {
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
            selected: contents.selected.map(|row| row.0),
            theme: contents.theme,
        };
        let ui = &inside(ui, rect);
        let mut graph = GraphWindow::default();
        let mut labelled = None;
        let key = |row: usize| {
            contents
                .history
                .commit(CommitRow(row))
                .map(|commit| commit.id)
        };
        let mut action = list.show(ui, &mut self.scroll, key, |ui, entry| {
            let row = CommitRow(entry.index);
            graph.load(contents.history, row, list.rows_on_screen());
            let Some(commit) = contents.history.commit(row) else {
                return;
            };
            entry.describe(&commit.subject);
            contents.paint_background(ui, entry);
            menu(Target::Commit(commit), &entry.response);
            let labels = labels_of(&self.labels, commit);
            if contents.paint_cells(ui, entry, &columns, &graph, labels, &mut menu) {
                labelled = Some(entry.index);
            }
        });
        if labelled.is_some() {
            ui.memory_mut(|memory| memory.request_focus(list.id));
            action.selected = labelled.filter(|_| labelled != list.selected);
        }
        action.into()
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
        } else if self.found.contains(&CommitRow(entry.index)) {
            self.theme.surface.selected
        } else if entry.response.hovered() {
            self.theme.surface.hovered
        } else {
            return;
        };
        ui.painter().rect_filled(entry.rect, 0.0, fill);
    }

    /// Draw the columns of a row. Returns whether one of its labels was clicked.
    fn paint_cells(
        &self,
        ui: &Ui,
        entry: &Entry,
        columns: &[(Column, Range<f32>)],
        graph: &GraphWindow,
        labels: &[Label],
        menu: &mut impl FnMut(Target<'_>, &Response),
    ) -> bool {
        let row = CommitRow(entry.index);
        let Some(commit) = self.history.commit(row) else {
            return false;
        };
        let start = entry.rect.left();
        let mut is_clicked = false;
        for (column, range) in columns {
            let across = start + range.start + PADDING..=start + range.end;
            let cell = Rect::from_x_y_ranges(across, entry.rect.y_range());
            if *column == Column::Subject {
                let cell = graph.paint(ui, cell, row, self.theme);
                let (rest, is_label) = self.paint_labels(ui, cell, entry, labels, menu);
                is_clicked |= is_label;
                self.paint_subject(ui, rest, entry, commit);
            } else {
                self.paint_text(ui, cell, entry, *column, commit);
            }
        }
        is_clicked
    }

    fn ink(&self, entry: &Entry, colour: Color32) -> Color32 {
        if entry.is_selected {
            self.theme.ink.on_accent
        } else {
            colour
        }
    }

    /// Draw the labels of a commit. Returns what they leave of the cell, and whether one of them
    /// was clicked.
    fn paint_labels(
        &self,
        ui: &Ui,
        cell: Rect,
        entry: &Entry,
        labels: &[Label],
        menu: &mut impl FnMut(Target<'_>, &Response),
    ) -> (Rect, bool) {
        let id = entry.response.id;
        let (left, responses) = show_labels(ui, cell, id, labels, self.theme);
        let mut is_clicked = false;
        for (label, response) in responses {
            is_clicked |= response.clicked();
            menu(Target::Label(label), &response);
        }
        (cell.with_min_x(left + 2.0), is_clicked)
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
    first: CommitRow,
    rows: Vec<GraphRow>,
}

impl GraphWindow {
    /// Work out the graph, the first time that a row is about to be drawn.
    fn load(&mut self, history: &History, row: CommitRow, count: usize) {
        if self.rows.is_empty() {
            self.first = CommitRow(row.0.saturating_sub(1));
            let end = CommitRow(row.0.saturating_add(count));
            self.rows = history.graph(self.first..end);
        }
    }

    fn get(&self, row: CommitRow) -> Option<&GraphRow> {
        self.rows.get(row.0.checked_sub(self.first.0)?)
    }

    /// Draw the graph of a row, and return what it leaves of the cell.
    fn paint(&self, ui: &Ui, cell: Rect, row: CommitRow, theme: &Theme) -> Rect {
        let Some(graph) = self.get(row) else {
            return cell;
        };
        let above = row.0.checked_sub(1);
        let above = above.and_then(|above| self.get(CommitRow(above)));
        let most = (cell.width() - ROOM_FOR_SUBJECT).max(cell.width() / 2.0);
        let most_lanes = lanes_within(most);
        let lanes = lanes_in_use(above, graph);
        let is_cut = lanes as f32 * LANE_WIDTH > most;
        let drawn = if is_cut { most_lanes } else { lanes };
        // A line from a lane that is cut off in the row above stays behind the same edge.
        let end = cell.left() + drawn.max(most_lanes) as f32 * LANE_WIDTH;
        let painter = ui.painter_at(cell.with_max_x(end.min(cell.right())));
        if let Some(above) = above {
            let cell = cell.translate(egui::vec2(0.0, -cell.height()));
            paint_lines(&painter, cell, above);
        }
        paint_lines(&painter, cell, graph);
        paint_dot(&painter, cell, graph);
        let mut used = drawn;
        if is_cut {
            let ink = theme.surface.outline;
            paint_end(&ui.painter_at(cell), cell, graph, drawn, ink);
            used = used.saturating_add(1);
        }
        let width = used as f32 * LANE_WIDTH;
        cell.with_min_x((cell.left() + width + 4.0).min(cell.right()))
    }
}
