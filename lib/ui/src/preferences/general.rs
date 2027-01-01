use super::{Page, change};
use crate::{history::column_title, icon::Icon, theme::Theme, widget::icon_button};
use egui::{Grid, Ui};
use gitgrs_settings::Column;

pub(super) fn show(page: &mut Page<'_, '_>) {
    let general = &page.env.preferences.general;
    page.section("Push", |page| {
        page.check(
            "Fill in the push dialog with a guess",
            general.smart_push,
            |preferences, is_on| preferences.general.smart_push = is_on,
        );
    });
    page.section("New branches", |page| {
        page.check(
            "Check out a branch after creating it",
            general.check_out_created_branch,
            |preferences, is_on| preferences.general.check_out_created_branch = is_on,
        );
    });
    page.section("Columns of the list of commits", |page| {
        page.check(
            "Show the names of the columns",
            general.show_column_headers,
            |preferences, is_on| preferences.general.show_column_headers = is_on,
        );
        show_columns(page, &general.columns);
    });
}

/// What the user does to the columns.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Edit {
    Toggle(Column),
    /// Swap a column with the one before it.
    MoveUp(Column),
    MoveDown(Column),
}

/// The visible columns with an edit applied to them. At least one stays.
fn edited(columns: Vec<Column>, edit: Edit) -> Vec<Column> {
    let mut columns = columns;
    let place = |wanted| columns.iter().position(|column| *column == wanted);
    let swapped = match edit {
        Edit::Toggle(column) if !columns.contains(&column) => {
            columns.push(column);
            None
        }
        Edit::Toggle(column) => {
            if columns.len() > 1 {
                columns.retain(|shown| *shown != column);
            }
            None
        }
        Edit::MoveUp(column) => place(column).and_then(|place| place.checked_sub(1)),
        Edit::MoveDown(column) => place(column),
    };
    let after = swapped.and_then(|first| columns.get_mut(first..)?.get_mut(..2));
    if let Some([first, second]) = after {
        std::mem::swap(first, second);
    }
    columns
}

/// A column that can be switched and moved.
struct ColumnRow {
    column: Column,
    /// Where it is among the visible ones, if it is visible.
    place: Option<usize>,
    /// How many are visible.
    count: usize,
}

impl ColumnRow {
    /// Draw the cells of the row, and say what the user does to it.
    fn show(&self, ui: &mut Ui, theme: &Theme) -> Option<Edit> {
        let mut edit = None;
        let mut is_on = self.place.is_some();
        let is_alone = is_on && self.count == 1;
        ui.add_enabled_ui(!is_alone, |ui| {
            ui.set_min_width(260.0);
            if ui.checkbox(&mut is_on, column_title(self.column)).changed() {
                edit = Some(Edit::Toggle(self.column));
            }
        });
        let is_after_one = self.place.is_some_and(|place| place > 0);
        let next = self.place.map(|place| place.saturating_add(1));
        let is_before_one = next.is_some_and(|next| next < self.count);
        for (icon, name, can_move, moved) in [
            (Icon::Up, "Move up", is_after_one, Edit::MoveUp(self.column)),
            (
                Icon::Down,
                "Move down",
                is_before_one,
                Edit::MoveDown(self.column),
            ),
        ] {
            let button = ui.add_enabled_ui(can_move, |ui| icon_button(ui, icon, name, theme));
            if button.inner.clicked() {
                edit = Some(moved);
            }
        }
        ui.end_row();
        edit
    }
}

/// Draw the visible columns in their order, and the others below them.
fn show_columns(page: &mut Page<'_, '_>, columns: &[Column]) {
    let hidden = Column::ALL
        .into_iter()
        .filter(|column| !columns.contains(column));
    let rows = columns.iter().copied().chain(hidden).enumerate();
    let rows = rows.map(|(index, column)| ColumnRow {
        column,
        place: Some(index).filter(|index| *index < columns.len()),
        count: columns.len(),
    });
    let theme = page.env.theme;
    let grid = Grid::new("columns").num_columns(3);
    let edit = grid.show(page.ui, |ui| {
        let edits = rows.filter_map(|row| row.show(ui, theme));
        edits.last()
    });
    if let Some(edit) = edit.inner {
        change(page.env, edit, |preferences, edit| {
            let columns = &mut preferences.general.columns;
            *columns = edited(std::mem::take(columns), edit);
        });
    }
}

#[cfg(test)]
mod tests;
