use super::{
    choice::Manner,
    files::{Item, ItemKind, Section},
    listing::{Listing, Motion, Row},
    menu::{Request, show_menu},
};
use crate::{
    bidi::line_field,
    icon::Icon,
    keyboard::claim_keys,
    list::{Entry, List},
    scroll::Scroll,
    theme::{ROW_HEIGHT, TEXT_SIZE, Theme},
    widget::{boldness, describe_choice, elide_middle, inside, line},
};
use egui::{
    Align2, Color32, FontId, Id, Key, Modifiers, Popup, Rect, Response, Role, Spinner, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use gitgrs_git::ChangeKind;
use gitgrs_viewport::Rows;
use std::sync::LazyLock;

const FILTER_HEIGHT: f32 = 46.0;
const INDENTATION: f32 = 12.0;
const ICON: f32 = 14.0;

static LIST: LazyLock<Id> = LazyLock::new(|| Id::unique("changed files"));
static FILTER: LazyLock<Id> = LazyLock::new(|| Id::unique("filter of the changed files"));

/// The list of changed files, and the field that filters it.
#[derive(Default)]
pub(super) struct Sidebar {
    pub(super) listing: Listing,
    filter: String,
    scroll: Scroll,
}

/// What the user did to the list.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct SidebarAction {
    /// Whether other files are chosen now.
    pub(super) has_changed: bool,
    pub(super) request: Option<Request>,
}

/// What the keyboard does to the list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    /// Go to another row, and select it unless there is no way to.
    Go(Motion, Option<Manner>),
    SelectAll,
    Activate,
}

/// The keys of the list. One with more modifiers is before the same one with fewer, which would
/// take it otherwise.
fn steps(page: usize) -> Vec<(Modifiers, Key, Step)> {
    let all = usize::MAX;
    let motions = [
        (Key::ArrowUp, Motion::Up(1)),
        (Key::ArrowDown, Motion::Down(1)),
        (Key::PageUp, Motion::Up(page)),
        (Key::PageDown, Motion::Down(page)),
        (Key::Home, Motion::Up(all)),
        (Key::End, Motion::Down(all)),
    ];
    let manners = [
        (Modifiers::SHIFT, Some(Manner::Extend)),
        (Modifiers::COMMAND, None),
        (Modifiers::NONE, Some(Manner::Replace)),
    ];
    let moves = manners.iter().flat_map(|(modifiers, manner)| {
        let step = |(key, motion)| (*modifiers, key, Step::Go(motion, *manner));
        motions.map(step)
    });
    let others = [
        (Modifiers::COMMAND, Key::A, Step::SelectAll),
        (Modifiers::NONE, Key::Enter, Step::Activate),
        (Modifiers::NONE, Key::Space, Step::Activate),
    ];
    moves.chain(others).collect()
}

impl Sidebar {
    pub(super) fn focus_filter(ui: &Ui) {
        ui.memory_mut(|memory| memory.request_focus(*FILTER));
    }

    /// Draw the sidebar. Returns what the user did to the files.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        is_reading: bool,
        theme: &Theme,
    ) -> SidebarAction {
        let before = self.listing.choice.clone();
        ui.painter().rect_filled(rect, 0.0, theme.surface.pane);
        let (top, list) = rect.split_top_bottom_at_y(rect.top() + FILTER_HEIGHT);
        let is_filtered = self.show_filter(ui, top, is_reading);
        if ui.memory(|memory| memory.top_modal_layer().is_none()) {
            claim_keys(ui, *LIST);
        }
        let is_focused = ui.memory(|memory| memory.has_focus(*LIST));
        let has_keys = is_focused && !Popup::is_any_open(ui.ctx());
        let activated = has_keys && self.react_to_keys(ui, list);
        let request = self.show_list(ui, list, theme);
        SidebarAction {
            has_changed: is_filtered || before != self.listing.choice,
            request: request.or(activated.then_some(Request::Activate)),
        }
    }

    /// Returns whether the filter is another one now.
    fn show_filter(&mut self, ui: &mut Ui, rect: Rect, is_reading: bool) -> bool {
        let mut bar = inside(ui, rect.shrink2(vec2(8.0, 8.0)));
        bar.horizontal_centered(|ui| {
            let spinner = if is_reading { 26.0 } else { 0.0 };
            let width = ui.available_width() - spinner;
            let response = line_field(ui, &mut self.filter, *FILTER, |field| {
                field.hint_text("Filter files").desired_width(width)
            });
            response.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Filter files"));
            if is_reading {
                ui.add(Spinner::new().size(16.0));
            }
        });
        self.listing.set_filter(&self.filter)
    }

    fn list<'list>(&self, rect: Rect, theme: &'list Theme) -> List<'list> {
        let cursor = self.listing.choice.cursor;
        List {
            id: *LIST,
            rect,
            rows: Rows {
                count: self.listing.row_count(),
                height: ROW_HEIGHT,
            },
            selected: cursor.and_then(|row| self.listing.position(row)),
            theme,
        }
    }

    /// Returns whether the selection was activated.
    fn react_to_keys(&mut self, ui: &Ui, rect: Rect) -> bool {
        let mut is_activated = false;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a cast of a float saturates"
        )]
        let page = (rect.height() as usize).checked_div(ROW_HEIGHT as usize);
        let page = page.unwrap_or_default().saturating_sub(1).max(1);
        for (modifiers, key, step) in steps(page) {
            let count = ui.input_mut(|input| input.count_and_consume_key(modifiers, key));
            for _ in 0..count {
                is_activated |= self.take(step);
            }
        }
        is_activated
    }

    fn take(&mut self, step: Step) -> bool {
        let listing = &mut self.listing;
        let cursor = listing.choice.cursor;
        match step {
            Step::Activate => match cursor {
                Some(row) if !listing.choice.is_selected(row) => {
                    listing.select(row, Manner::Replace);
                }
                _ => return true,
            },
            Step::SelectAll => listing.select_all(),
            Step::Go(motion, manner) => {
                let Some(row) = listing.moved(cursor, motion) else {
                    return false;
                };
                match manner {
                    Some(manner) => listing.select(row, manner),
                    None => listing.choice.cursor = Some(row),
                }
                if let Some(position) = listing.position(row) {
                    let rows = Rows {
                        count: listing.row_count(),
                        height: ROW_HEIGHT,
                    };
                    self.scroll.reveal_row(rows, position);
                }
            }
        }
        false
    }

    fn show_list(&mut self, ui: &mut Ui, rect: Rect, theme: &Theme) -> Option<Request> {
        let mut scroll = self.scroll;
        let mut clicked = None;
        let mut request = None;
        let list = self.list(rect, theme);
        let key = |index: usize| self.listing.key(index);
        list.show(&inside(ui, rect), &mut scroll, key, |ui, entry| {
            let Some(row) = self.listing.row(entry.index) else {
                return;
            };
            self.paint_row(ui, entry, row, theme);
            if row.is_selectable() {
                clicked = clicked.or(self.clicked(ui, &entry.response, row));
                request = request.or(self.asked(ui, &entry.response));
            }
        });
        self.scroll = scroll;
        if let Some((row, manner)) = clicked {
            self.listing.select(row, manner);
        }
        request
    }

    /// The row to select because of a click, and how.
    fn clicked(&self, ui: &Ui, response: &Response, row: Row) -> Option<(Row, Manner)> {
        // The menu is about everything that is selected, if the row is a part of it.
        let is_other = response.secondary_clicked() && !self.listing.choice.covers(row);
        if response.clicked() {
            Some((row, manner(ui)))
        } else {
            is_other.then_some((row, Manner::Replace))
        }
    }

    /// What a double click or the menu asks for.
    fn asked(&self, ui: &Ui, response: &Response) -> Option<Request> {
        let is_activated = response.double_clicked() && manner(ui) == Manner::Replace;
        let activated = is_activated.then_some(Request::Activate);
        activated.or(show_menu(response, &self.listing))
    }

    fn paint_background(&self, ui: &Ui, entry: &Entry, row: Row, theme: &Theme) {
        let fill = if self.listing.choice.is_selected(row) {
            theme.surface.accent
        } else if row.is_selectable() && entry.response.hovered() {
            theme.surface.hovered
        } else {
            return;
        };
        ui.painter().rect_filled(entry.rect, 0.0, fill);
    }

    fn paint_row(&self, ui: &Ui, entry: &Entry, row: Row, theme: &Theme) {
        let is_selected = self.listing.choice.is_selected(row);
        let painter = ui.painter();
        self.paint_background(ui, entry, row, theme);
        let ink = if is_selected {
            theme.ink.on_accent
        } else {
            theme.ink.text
        };
        let header = entry.rect.shrink2(vec2(INDENTATION, 0.0));
        let rect = header.with_min_x(header.left() + INDENTATION);
        let font = FontId::proportional(TEXT_SIZE);
        match row {
            Row::Header(section) => {
                let title = self.title(section);
                describe_choice(&entry.response, &title, is_selected);
                paint_bold(ui, header, &title, ink);
            }
            Row::Placeholder(section) => {
                let is_filtered = !self.listing.files.lists.get(section).is_empty();
                let text = if is_filtered {
                    "No file matches the filter"
                } else {
                    section.emptiness()
                };
                line(painter, rect, text, font, theme.ink.dim);
            }
            Row::Item(section, index) => {
                if let Some(item) = self.listing.item(section, index) {
                    let path = item.path.to_string();
                    describe_choice(&entry.response, &path, is_selected);
                    paint_item(ui, rect, item, &path, section, ink, is_selected, theme);
                }
            }
        }
        if !is_selected && self.listing.choice.cursor == Some(row) {
            outline_cursor(ui, entry.rect, theme);
        }
    }

    /// The name of a section, and how many files of it are shown.
    fn title(&self, section: Section) -> String {
        match self.listing.visible(section).len() {
            0 => section.title().to_owned(),
            count => format!("{} ({count})", section.title()),
        }
    }
}

/// What the modifiers make of a click.
fn manner(ui: &Ui) -> Manner {
    let modifiers = ui.input(|input| input.modifiers);
    if modifiers.shift {
        Manner::Extend
    } else if modifiers.command {
        Manner::Toggle
    } else {
        Manner::Replace
    }
}

/// Show where the keyboard is, while the list has the focus.
fn outline_cursor(ui: &Ui, rect: Rect, theme: &Theme) {
    if ui.memory(|memory| memory.has_focus(*LIST)) {
        let stroke = Stroke::new(1.0, theme.ink.link);
        let painter = ui.painter();
        painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
    }
}

/// Write a line twice, one beside the other, because there is no bold font.
fn paint_bold(ui: &Ui, rect: Rect, text: &str, ink: Color32) {
    let font = FontId::proportional(TEXT_SIZE);
    for shift in [0.0, boldness(ui.pixels_per_point())] {
        let position = pos2(rect.left() + shift, rect.center().y);
        ui.painter()
            .text(position, Align2::LEFT_CENTER, text, font.clone(), ink);
    }
}

#[expect(clippy::too_many_arguments, reason = "what a row is made of")]
fn paint_item(
    ui: &Ui,
    rect: Rect,
    item: &Item,
    path: &str,
    section: Section,
    ink: Color32,
    is_selected: bool,
    theme: &Theme,
) {
    let (icon, colour) = symbol(item, section, theme);
    let colour = if is_selected { ink } else { colour };
    let square = Rect::from_center_size(
        pos2(rect.left() + ICON / 2.0, rect.center().y),
        vec2(ICON, ICON),
    );
    icon.paint(ui.painter(), square, colour);
    let rect = rect.with_min_x(square.right() + 8.0);
    let font = FontId::proportional(TEXT_SIZE);
    let path = elide_middle(ui.painter(), path, &font, rect.width());
    line(ui.painter(), rect, &path, font, ink);
}

/// What happened to a file in the section that it is in.
fn symbol(item: &Item, section: Section, theme: &Theme) -> (Icon, Color32) {
    let ink = &theme.ink;
    if item.is_submodule() || item.kind == ItemKind::Nested {
        return (Icon::Submodule, ink.dim);
    }
    if item.is_conflict() {
        return (Icon::Conflict, ink.warning);
    }
    let kind = item.change().map(|change| change.kind());
    match kind {
        _ if section == Section::Untracked => (Icon::Add, ink.success),
        Some(ChangeKind::Added) => (Icon::Add, ink.success),
        Some(ChangeKind::Deleted) => (Icon::Delete, ink.error),
        _ => (Icon::Edit, ink.link),
    }
}
