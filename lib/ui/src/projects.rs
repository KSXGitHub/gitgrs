//! The list of the repositories that were opened.

pub(crate) use add::{choose as choose_to_add, choose_to_open};
pub(crate) use clone::ask as ask_to_clone;

use crate::{
    Start,
    env::{Effect, Env, WindowCommand},
    header::{GAP, Place},
    icon::Icon,
    keyboard::claim_keys,
    list::{Entry, List},
    scroll::Scroll,
    theme::{HEADER_BUTTON, TEXT_SIZE, Theme},
    widget::{context_menu, header_toggle, inside},
};
use details::{AllDetails, Known};
use egui::{
    Align2, Button, FontId, Id, Key, Modifiers, Popup, Rect, Response, RichText, Stroke,
    StrokeKind, Ui, vec2,
};
use finder::Finder;
use gitgrs_git::Timestamp;
use gitgrs_settings::{Project, Projects};
use gitgrs_text::{spell_controls, spell_controls_in_lines};
use gitgrs_viewport::Rows;
use row::Row;
use std::{
    collections::BTreeSet,
    mem::take,
    path::{Path, PathBuf},
    sync::Arc,
};
use welcome::Welcome;

mod add;
mod clone;
mod details;
mod finder;
mod remove;
mod row;
mod welcome;

const WIDTH: f32 = 620.0;
const MARGIN: f32 = 28.0;
const STRIP_HEIGHT: f32 = 56.0;
const CANCEL_WIDTH: f32 = 72.0;

/// The screen that lists the projects.
#[derive(Default)]
pub(crate) struct ProjectsView {
    finder: Finder,
    /// The projects as they were when [`Self::shown`] was made.
    known: Arc<Projects>,
    /// Those that the search leaves.
    shown: Vec<Project>,
    details: AllDetails,
    /// The row that the keyboard acts on.
    selected: Option<PathBuf>,
    /// The checked rows, while rows can be checked.
    checked: Option<BTreeSet<PathBuf>>,
    scroll: Scroll,
    welcome: Welcome,
}

/// What somebody does to a row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RowAction {
    /// Open the repository, or check the row while rows can be checked.
    Activate,
    OpenInWindow,
    /// Check the row, and let others be checked.
    Check,
    Remove,
    DeleteSources,
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    spell_controls(&name.to_string_lossy()).into_owned()
}

impl ProjectsView {
    /// Prepare for being shown again, after something else was.
    pub(crate) fn refresh(&mut self) {
        self.reload();
        self.finder.close();
        self.checked = None;
        self.selected = None;
        self.scroll = Scroll::default();
    }

    /// Look at the repositories and at the configuration of git again.
    pub(crate) fn reload(&mut self) {
        self.details.outdate();
        self.welcome.refresh();
    }

    pub(crate) fn title(&self) -> String {
        match &self.checked {
            None => "Projects".to_owned(),
            Some(checked) => format!("{} selected", checked.len()),
        }
    }

    /// Whether the search bar is there, or nothing where there is nothing to search.
    pub(crate) fn is_searching(&self, env: &Env<'_>) -> Option<bool> {
        let has_projects = env.files.projects.get().count() > 0;
        (has_projects && self.checked.is_none()).then_some(self.finder.is_open())
    }

    pub(crate) fn toggle_search(&mut self) {
        self.finder.toggle();
    }

    /// Draw what the header bar has at the left.
    pub(crate) fn show_header_start(&self, ui: &mut Ui, env: &mut Env<'_>) {
        if self.checked.is_some() {
            return;
        }
        let button = |ui: &mut Ui, label: &str| {
            let button = Button::new(label).min_size(vec2(72.0, 36.0));
            ui.add(button).clicked()
        };
        if button(ui, "Clone") {
            ask_to_clone(env);
        }
        if button(ui, "Add") {
            choose_to_add(env);
        }
    }

    /// What the header bar has to know about the buttons that it has room for.
    pub(crate) fn place(&self, env: &Env<'_>) -> Place {
        let menu = HEADER_BUTTON.x;
        let end_width = if self.checked.is_some() {
            CANCEL_WIDTH + GAP + menu
        } else if env.files.projects.get().count() > 0 {
            HEADER_BUTTON.x + GAP + menu
        } else {
            menu
        };
        Place::Projects { end_width }
    }

    /// Draw the button that lets rows be checked.
    pub(crate) fn show_header_end(&mut self, ui: &mut Ui, env: &Env<'_>) {
        if self.checked.is_some() {
            let cancel = Button::new("Cancel").min_size(vec2(CANCEL_WIDTH, 36.0));
            if ui.add(cancel).clicked() {
                self.checked = None;
            }
        } else if env.files.projects.get().count() > 0 {
            let name = "Select and manage projects";
            if header_toggle(ui, Icon::Check, name, "", false, env.theme).clicked() {
                self.checked = Some(BTreeSet::new());
            }
        }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        self.details.poll();
        if env.files.projects.get().count() == 0 {
            self.checked = None;
            self.welcome.show(ui, rect, env);
            return;
        }
        if !env.is_blocked {
            self.react_to_keys(ui, env);
            claim_keys(ui, Id::unique("projects"));
        }
        let mut body = rect;
        if self.finder.is_open() {
            let (bar, rest) = body.split_top_bottom_at_y(body.top() + finder::HEIGHT);
            self.finder.show(ui, bar, env);
            body = rest;
        }
        self.filter(env);
        if self.checked.is_some() {
            let (rest, strip) = body.split_top_bottom_at_y(body.bottom() - STRIP_HEIGHT);
            self.show_strip(ui, strip, env);
            body = rest;
        }
        self.show_list(ui, body, env);
    }

    /// Work out which projects to show, if that can have changed.
    fn filter(&mut self, env: &Env<'_>) {
        let projects = env.files.projects.get();
        let has_changed = self.finder.take_change();
        if !has_changed && Arc::ptr_eq(&projects, &self.known) {
            return;
        }
        let matches = |project: &Project| {
            let path = env.user.abbreviate(project.path.as_ref());
            self.finder.admits(&path)
        };
        let all = projects.by_recency().into_iter();
        self.shown = all.filter(matches).collect();
        self.known = projects;
        if has_changed {
            self.scroll = Scroll::default();
            let first = self.shown.first().filter(|_| self.finder.is_open());
            self.selected = first.map(|project| project.path.clone().into());
        }
        if let Some(checked) = &mut self.checked {
            let paths: BTreeSet<&Path> = self.shown.iter().map(|one| one.path.as_ref()).collect();
            checked.retain(|path| paths.contains(path.as_path()));
        }
    }

    fn selected_row(&self) -> Option<usize> {
        let selected = self.selected.as_deref()?;
        let mut shown = self.shown.iter();
        shown.position(|project| project.path.as_ref() == selected)
    }

    fn react_to_keys(&mut self, ui: &Ui, env: &mut Env<'_>) {
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        if pressed(Modifiers::COMMAND, Key::F) {
            self.finder.toggle();
        }
        if self.checked.is_none() {
            self.finder.react_to_typing(ui);
        }
        let is_escaped = !Popup::is_any_open(ui.ctx()) && pressed(Modifiers::NONE, Key::Escape);
        if is_escaped && self.checked.take().is_none() && self.finder.is_open() {
            self.finder.close();
        }
        if !self.finder.has_focus(ui) {
            return;
        }
        let row = self.selected_row();
        let step = if pressed(Modifiers::NONE, Key::ArrowDown) {
            Some(row.map(|row| row.saturating_add(1)).unwrap_or_default())
        } else if pressed(Modifiers::NONE, Key::ArrowUp) {
            row.and_then(|row| row.checked_sub(1))
        } else {
            None
        };
        if let Some(row) = step.filter(|row| *row < self.shown.len()) {
            self.select(row);
            self.scroll.reveal_row(self.rows(), row);
        }
        if let Some(row) = row
            && pressed(Modifiers::NONE, Key::Enter)
        {
            self.perform(row, RowAction::Activate, env);
        }
    }

    fn select(&mut self, row: usize) {
        let project = self.shown.get(row);
        self.selected = project.map(|project| project.path.clone().into());
    }

    fn rows(&self) -> Rows {
        Rows {
            count: self.shown.len(),
            height: row::HEIGHT,
        }
    }

    fn show_list(&mut self, ui: &mut Ui, body: Rect, env: &mut Env<'_>) {
        if self.shown.is_empty() {
            return say_that_none_is_shown(ui, body, env.theme);
        }
        let list = List {
            id: Id::unique("projects"),
            rect: list_rect(self.rows(), body),
            rows: self.rows(),
            selected: self.selected_row(),
            theme: env.theme,
        };
        frame_list(ui, list.rect, env.theme);
        let mut scroll = self.scroll;
        let now = Timestamp::now_here();
        let mut chosen = None;
        let shown = take(&mut self.shown);
        let path = |row: usize| {
            shown
                .get(row)
                .map(|project| AsRef::<Path>::as_ref(&project.path))
        };
        let action = list.show(&inside(ui, list.rect), &mut scroll, path, |ui, entry| {
            let project = shown.get(entry.index);
            let asked = project.and_then(|project| self.show_row(ui, entry, project, now, env));
            if let Some(action) = asked {
                chosen = Some((entry.index, action));
            }
        });
        self.shown = shown;
        self.scroll = scroll;
        if let Some(row) = action.selected {
            self.select(row);
        }
        // The clicks of a double click have counted already, each on its own.
        let is_clicked = ui.input(|input| input.pointer.any_released());
        let entered = action.activated.filter(|_| !is_clicked);
        let entered = entered.map(|row| (row, RowAction::Activate));
        if let Some((row, action)) = chosen.or(entered) {
            self.perform(row, action, env);
        }
    }

    /// Draw a row, and say what the user does to it.
    fn show_row(
        &mut self,
        ui: &Ui,
        entry: &Entry,
        project: &Project,
        now: Timestamp,
        env: &Env<'_>,
    ) -> Option<RowAction> {
        let path: &Path = project.path.as_ref();
        let known = self.details.of(path, env);
        let row = Row {
            name: name(path),
            path: spell_controls(&env.user.abbreviate(path)).into_owned(),
            known,
            opened: (project.opened > 0).then_some(Timestamp {
                seconds: project.opened,
                ..now
            }),
            is_checked: self.checked.as_ref().map(|checked| checked.contains(path)),
        };
        entry.describe(&row.name);
        row.paint(ui, entry, now.seconds, env.theme);
        if let Known::Missing(reason) = known {
            entry
                .response
                .clone()
                .on_hover_text(spell_controls_in_lines(reason));
        }
        if entry.response.clicked() {
            return Some(RowAction::Activate);
        }
        if self.checked.is_some() {
            return None;
        }
        row_menu(&entry.response)
    }

    fn perform(&mut self, row: usize, action: RowAction, env: &mut Env<'_>) {
        let Some(project) = self.shown.get(row) else {
            return;
        };
        let path: PathBuf = project.path.clone().into();
        match (action, &mut self.checked) {
            (RowAction::Activate, None) => env.emit(Effect::Open(path)),
            (RowAction::Activate, Some(checked)) => {
                if !checked.remove(&path) {
                    checked.insert(path);
                }
            }
            (RowAction::Check, checked) => {
                checked.get_or_insert_default().insert(path);
            }
            (RowAction::OpenInWindow, _) => env.command(WindowCommand::Open(Start::on(path))),
            (RowAction::Remove, _) => remove::forget(vec![path], env),
            (RowAction::DeleteSources, _) => remove::ask_to_delete(vec![path], env),
        }
    }

    /// Draw what can be done with the checked rows.
    fn show_strip(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        let surface = &env.theme.surface;
        ui.painter().rect_filled(rect, 0.0, surface.header_bar);
        let Some(checked) = &mut self.checked else {
            return;
        };
        let mut ui = inside(ui, rect.shrink2(vec2(12.0, 10.0)));
        let paths: Vec<PathBuf> = checked.iter().cloned().collect();
        let has_some = !paths.is_empty();
        let mut is_done = false;
        ui.horizontal(|ui| {
            if ui.button("Select all").clicked() {
                let all = self.shown.iter().map(|project| project.path.clone().into());
                *checked = all.collect();
            }
            ui.add_enabled_ui(has_some, |ui| {
                if ui.button("Remove from the list").clicked() {
                    remove::forget(paths.clone(), env);
                    is_done = true;
                }
                let ink = env.theme.ink.on_accent;
                let delete = RichText::new("Delete sources…").color(ink);
                let delete = Button::new(delete).fill(env.theme.diff.removed_count);
                if ui.add(delete).clicked() {
                    remove::ask_to_delete(paths, env);
                    is_done = true;
                }
            });
        });
        if is_done {
            self.checked = None;
        }
    }
}

fn say_that_none_is_shown(ui: &Ui, body: Rect, theme: &Theme) {
    ui.painter().text(
        body.center(),
        Align2::CENTER_CENTER,
        "No project has that in its name or its path",
        FontId::proportional(TEXT_SIZE),
        theme.ink.dim,
    );
}

/// Where the list goes, which is as high as its rows if there is room for them.
fn list_rect(rows: Rows, body: Rect) -> Rect {
    let wanted = rows.total_height() as f32;
    let height = wanted.min(body.height() - 2.0 * MARGIN).max(0.0);
    let width = WIDTH.min(body.width() - 2.0 * MARGIN).max(0.0);
    let corner = body.center_top() + vec2(-width / 2.0, MARGIN);
    Rect::from_min_size(corner.round(), vec2(width, height).round())
}

fn frame_list(ui: &Ui, rect: Rect, theme: &Theme) {
    let stroke = Stroke::new(1.0, theme.surface.border);
    let fill = theme.surface.content;
    let painter = ui.painter();
    painter.rect(rect, 0.0, fill, stroke, StrokeKind::Outside);
}

/// Lines in the menu of a row are between the groups.
const MENU: [&[(&str, RowAction)]; 3] = [
    &[
        ("Open", RowAction::Activate),
        ("Open in new window", RowAction::OpenInWindow),
    ],
    &[("Select", RowAction::Check)],
    &[
        ("Remove from the list", RowAction::Remove),
        ("Delete sources…", RowAction::DeleteSources),
    ],
];

fn row_menu(row: &Response) -> Option<RowAction> {
    let mut chosen = None;
    context_menu(row, |ui| {
        for (index, items) in MENU.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            let clicked = items
                .iter()
                .filter(|(label, _)| ui.button(*label).clicked());
            chosen = clicked.map(|(_, action)| *action).last().or(chosen);
        }
    });
    chosen
}

#[cfg(test)]
mod tests;
