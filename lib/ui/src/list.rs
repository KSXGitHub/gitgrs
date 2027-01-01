use crate::{
    scroll::{Scroll, View},
    theme::Theme,
    widget::describe_choice,
};
use egui::{EventFilter, Id, Key, Modifiers, Popup, Rect, Response, Sense, Ui};
use gitgrs_viewport::Rows;

/// A list of rows of the same height, of which one may be selected.
pub(crate) struct List<'list> {
    pub(crate) id: Id,
    pub(crate) rect: Rect,
    pub(crate) rows: Rows,
    pub(crate) selected: Option<usize>,
    pub(crate) theme: &'list Theme,
}

/// A row that is on screen.
pub(crate) struct Entry {
    pub(crate) index: usize,
    pub(crate) rect: Rect,
    pub(crate) is_selected: bool,
    pub(crate) response: Response,
}

/// What the user did to a list.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ListAction {
    /// The row that is selected now, if that is another one than before.
    pub(crate) selected: Option<usize>,
    /// The row that was double-clicked, or selected when Enter was pressed.
    pub(crate) activated: Option<usize>,
    turn: Option<Turn>,
}

/// What the arrow keys do in a tree.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Turn {
    /// Right goes into a row.
    Into,
    /// Left goes out of one.
    OutOf,
}

/// A row of a list that is a tree.
pub(crate) trait Branch {
    /// How many rows it is under.
    fn depth(&self) -> u16;
    /// Whether what is under it is shown. Nothing for a row that nothing can be under.
    fn is_open(&self) -> Option<bool>;
}

/// Kept while a menu that the keyboard has opened has the focus of its list.
#[derive(Clone, Default)]
struct HasLentFocus;

/// Whether the key for the menu of something has been pressed.
fn is_menu_wanted(ui: &Ui) -> bool {
    ui.input_mut(|input| {
        input.consume_key(Modifiers::NONE, Key::Menu)
            || input.consume_key(Modifiers::SHIFT, Key::F10)
    })
}

impl Entry {
    /// Tell tests and assistive technology what the row says.
    pub(crate) fn describe(&self, name: &str) {
        describe_choice(&self.response, name, self.is_selected);
    }
}

impl ListAction {
    /// The row that the arrow keys open or close in a tree. Left goes from a row that is closed
    /// to the one that it is under.
    pub(crate) fn turn(&mut self, selected: Option<usize>, rows: &[impl Branch]) -> Option<usize> {
        let turn = self.turn?;
        let row = self.selected.or(selected)?;
        let branch = rows.get(row)?;
        match (turn, branch.is_open()) {
            (Turn::Into, Some(false)) | (Turn::OutOf, Some(true)) => return Some(row),
            (Turn::Into, _) => {}
            (Turn::OutOf, _) => {
                let mut before = rows.iter().take(row);
                let parent = before.rposition(|other| other.depth() < branch.depth());
                self.selected = parent.or(self.selected);
            }
        }
        None
    }
}

impl List<'_> {
    /// Draw the rows that are on screen, each of them with `draw`.
    pub(crate) fn show(
        &self,
        ui: &Ui,
        scroll: &mut Scroll,
        mut draw: impl FnMut(&Ui, &Entry),
    ) -> ListAction {
        let mut action = ListAction::default();
        let list = ui.interact(self.rect, self.id, Sense::click());
        let mut wants_menu = false;
        if list.has_focus() {
            wants_menu = is_menu_wanted(ui);
            action = self.react_to_keys(ui);
        }
        if let Some(row) = action.selected {
            scroll.reveal_row(self.rows, row);
        }
        let content = self.rows.total_height();
        let view = scroll.view(ui, self.rect, content);
        for index in view.visible(self.rows) {
            let entry = self.entry(ui, &view, index);
            if entry.response.clicked() || entry.response.secondary_clicked() {
                list.request_focus();
                action.selected = Some(index).filter(|index| Some(*index) != self.selected);
            }
            if entry.response.double_clicked() {
                action.activated = Some(index);
            }
            if wants_menu && entry.is_selected {
                self.open_menu(ui, &entry);
            }
            draw(ui, &entry);
        }
        self.take_focus_back(ui);
        scroll.bar(ui, self.id, &view, content, self.theme);
        action
    }

    fn entry(&self, ui: &Ui, view: &View, index: usize) -> Entry {
        let rect = view.row(self.rows, index);
        let shown = rect.intersect(self.rect);
        let id = self.id.with(index);
        Entry {
            index,
            rect,
            is_selected: self.selected == Some(index),
            response: ui.interact(shown, id, Sense::click()),
        }
    }

    /// Open the menu of a row, if it has one.
    fn open_menu(&self, ui: &Ui, entry: &Entry) {
        Popup::open_id(ui.ctx(), Popup::default_response_id(&entry.response));
        ui.memory_mut(|memory| memory.surrender_focus(self.id));
        ui.data_mut(|data| data.insert_temp(self.id, HasLentFocus));
    }

    /// Have the focus again once a menu has closed that the keyboard had opened.
    fn take_focus_back(&self, ui: &Ui) {
        let has_lent = ui.data(|data| data.get_temp::<HasLentFocus>(self.id).is_some());
        if has_lent && !Popup::is_any_open(ui.ctx()) {
            ui.data_mut(|data| data.remove_temp::<HasLentFocus>(self.id));
            ui.memory_mut(|memory| memory.request_focus(self.id));
        }
    }

    fn react_to_keys(&self, ui: &Ui) -> ListAction {
        let filter = EventFilter {
            vertical_arrows: true,
            horizontal_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(self.id, filter));
        let Some(last) = self.rows.count.checked_sub(1) else {
            return ListAction::default();
        };
        let page = self.rows_per_page();
        let pressed = |key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key));
        let mut row = self.selected;
        let moves = [
            (Key::ArrowUp, 1, 0),
            (Key::ArrowDown, 0, 1),
            (Key::PageUp, page, 0),
            (Key::PageDown, 0, page),
            (Key::Home, last, 0),
            (Key::End, 0, last),
        ];
        for (key, up, down) in moves {
            for _ in 0..pressed(key) {
                // Without a selection the first key selects the first row.
                let moved = match row {
                    Some(row) => row.saturating_sub(up).saturating_add(down),
                    None => 0,
                };
                row = Some(moved.min(last));
            }
        }
        let into = (pressed(Key::ArrowRight) > 0).then_some(Turn::Into);
        let out_of = (pressed(Key::ArrowLeft) > 0).then_some(Turn::OutOf);
        ListAction {
            selected: row.filter(|row| Some(*row) != self.selected),
            activated: row.filter(|_| pressed(Key::Enter) > 0),
            turn: into.or(out_of),
        }
    }

    /// More rows than fit on the screen at once, by one or two.
    pub(crate) fn rows_on_screen(&self) -> usize {
        self.rows_per_page().saturating_add(3)
    }

    fn rows_per_page(&self) -> usize {
        #[expect(clippy::cast_precision_loss, reason = "a row is not that high")]
        let rows = self.rect.height() / self.rows.height.max(1) as f32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a cast of a float saturates"
        )]
        let rows = rows as usize;
        rows.saturating_sub(1).max(1)
    }
}
