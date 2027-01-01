//! Choosing a directory. This program links no library of the desktop, which would have a
//! dialog for it.

use crate::{
    dialog::{Choice, Confirm, Dialog, FIRST_FIELD, Step, focus_once, show_buttons},
    env::{Effect, Env},
    icon::Icon,
    list::{Entry as ListEntry, List},
    notice::sentence,
    scroll::Scroll,
    theme::{SMALL_TEXT_SIZE, TEXT_SIZE},
    widget::{icon_button, inside, line, put_cursor_at_end},
};
use egui::{
    Align2, FontId, Id, Key, Modifiers, Rect, RichText, Sense, StrokeKind, TextEdit, Ui, vec2,
};
use file::{NewFile, Obstacle};
use gitgrs_viewport::Rows;
use listing::{Entry, Listing};
use place::Place;
use std::{ffi::OsStr, io, path::PathBuf};

mod file;
mod listing;
mod place;

const WIDTH: f32 = 560.0;
const LIST_HEIGHT: f32 = 308.0;
const ROW_HEIGHT: u32 = 28;

/// What the user has answered.
#[derive(Debug)]
pub(crate) struct Chosen {
    pub(crate) path: PathBuf,
    /// Whether the option of the dialog is on.
    pub(crate) is_option_on: bool,
    /// Whether the user agrees to lose the file that is there.
    pub(crate) replaces: bool,
}

type Sequel = Box<dyn FnOnce(Chosen, &mut Env<'_>)>;

/// Lets the user choose a directory.
pub(crate) struct DirectoryDialog {
    words: Words,
    place: Place,
    listing: Listing,
    scroll: Scroll,
    shows_hidden: bool,
    is_option_on: bool,
    /// The file that is to be written into the directory, if the dialog asks for one.
    file: Option<NewFile>,
    /// Whether a directory can be chosen that is not there.
    may_be_new: bool,
    is_new: bool,
    sequel: Option<Sequel>,
}

struct Words {
    title: &'static str,
    confirm: &'static str,
    /// Something to switch on below the list.
    option: Option<&'static str>,
}

impl DirectoryDialog {
    pub(crate) fn new(title: &'static str, confirm: &'static str, start: PathBuf) -> Self {
        Self {
            words: Words {
                title,
                confirm,
                option: None,
            },
            place: Place::new(start),
            listing: Listing::default(),
            scroll: Scroll::default(),
            shows_hidden: false,
            is_option_on: false,
            file: None,
            may_be_new: false,
            is_new: true,
            sequel: None,
        }
    }

    pub(crate) fn with_option(mut self, option: &'static str) -> Self {
        self.words.option = Some(option);
        self
    }

    /// Ask for a file in the directory.
    pub(crate) fn for_file(self, name: String) -> Self {
        Self {
            file: Some(NewFile::new(name)),
            ..self
        }
    }

    pub(crate) fn may_be_new(self) -> Self {
        Self {
            may_be_new: true,
            ..self
        }
    }

    /// Show the dialog, and go on with what the user chooses.
    pub(crate) fn then(
        self,
        sequel: impl FnOnce(Chosen, &mut Env<'_>) + 'static,
        env: &mut Env<'_>,
    ) {
        env.emit(Effect::Show(Box::new(Self {
            sequel: Some(Box::new(sequel)),
            ..self
        })));
    }

    /// The directories to list.
    fn visible(&self) -> Vec<&Entry> {
        let entries = self.listing.entries.iter();
        let admitted = entries.filter(|entry| self.place.admits(&entry.name, self.shows_hidden));
        admitted.collect()
    }

    fn go_to(&mut self, place: Place, ui: &Ui) {
        self.place = place;
        self.scroll = Scroll::default();
        put_cursor_at_end(ui, *FIRST_FIELD, self.place.text());
    }

    /// Draw the field for the path. Returns whether Enter was pressed in it.
    fn show_field(&mut self, ui: &mut Ui, env: &Env<'_>) -> bool {
        let keeps_tab = self.complete(ui, env);
        let above = self.place.above();
        let row = ui.horizontal(|ui| {
            let up = ui.add_enabled_ui(above.is_some(), |ui| {
                icon_button(ui, Icon::Up, "Parent directory", env.theme).clicked()
            });
            let home = ui.button("Home").clicked();
            let mut text = self.place.text().to_owned();
            let field = TextEdit::singleline(&mut text)
                .id(*FIRST_FIELD)
                .lock_focus(keeps_tab)
                .desired_width(f32::INFINITY);
            let field = ui.add(field);
            if field.changed() {
                self.place.edit(text, env.user);
                self.scroll = Scroll::default();
            }
            let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if is_entered {
                // There may be something wrong, which the user goes on to correct.
                field.request_focus();
            }
            (up.inner, home, is_entered)
        });
        let (up, home, is_entered) = row.inner;
        if let Some(above) = above.filter(|_| up) {
            self.go_to(above, ui);
        }
        if home {
            self.go_to(Place::new(env.user.home.clone()), ui);
        }
        is_entered
    }

    /// Let Tab complete the path, and the arrows walk through the list. Returns whether the
    /// field keeps Tab for itself. Without anything to complete, Tab goes to the next widget.
    fn complete(&mut self, ui: &Ui, env: &Env<'_>) -> bool {
        if !ui.memory(|memory| memory.has_focus(*FIRST_FIELD)) {
            return false;
        }
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let visible = self.visible();
        let names = visible.iter().map(|entry| entry.name.as_os_str());
        let completed = self.place.completed(names);
        let keeps_tab = completed.is_some();
        let current = visible
            .iter()
            .position(|entry| entry.name == self.place.name());
        let step = if pressed(Key::ArrowDown) {
            Some(current.map(|row| row.saturating_add(1)).unwrap_or_default())
        } else if pressed(Key::ArrowUp) {
            current.and_then(|row| row.checked_sub(1))
        } else {
            None
        };
        let stepped = step.and_then(|row| visible.get(row));
        if let Some(name) = stepped.map(|entry| entry.name.clone()) {
            if let Some(row) = step {
                self.scroll.reveal_row(self.rows(), row);
            }
            self.place.choose(&name);
            put_cursor_at_end(ui, *FIRST_FIELD, self.place.text());
        } else if let Some(completed) = completed.filter(|_| pressed(Key::Tab)) {
            self.place.edit(completed, env.user);
            put_cursor_at_end(ui, *FIRST_FIELD, self.place.text());
        }
        keeps_tab
    }

    fn rows(&self) -> Rows {
        Rows {
            count: self.visible().len(),
            height: ROW_HEIGHT,
        }
    }

    fn show_list(&mut self, ui: &mut Ui, env: &Env<'_>) {
        let rect = frame_list(ui, env);
        let visible = self.visible();
        if visible.is_empty() {
            self.explain_empty_list(ui, rect, env);
            return;
        }
        let names = visible.iter().map(|entry| &entry.name);
        let list = List {
            id: Id::unique("directories"),
            rect,
            rows: self.rows(),
            selected: names.clone().position(|name| name == self.place.name()),
            theme: env.theme,
        };
        let mut scroll = self.scroll;
        let action = list.show(&inside(ui, rect), &mut scroll, |ui, row| {
            if let Some(entry) = visible.get(row.index) {
                paint(ui, row, entry, env);
            }
        });
        let name = |row: usize| names.clone().nth(row).cloned();
        let selected = action.selected.and_then(name);
        let entered = action.activated.and_then(name);
        self.scroll = scroll;
        if let Some(name) = selected {
            self.place.choose(&name);
            put_cursor_at_end(ui, *FIRST_FIELD, self.place.text());
        }
        if let Some(name) = entered {
            let directory = self.place.directory().join(name);
            self.go_to(Place::new(directory), ui);
        }
    }

    /// Say why the list is empty.
    fn explain_empty_list(&self, ui: &Ui, rect: Rect, env: &Env<'_>) {
        let text = match &self.listing.problem {
            // The note under the list says so.
            Some(problem) if problem.kind() == io::ErrorKind::NotFound => String::new(),
            Some(problem) => sentence(&problem.to_string()),
            None if self.listing.is_reading() => "Reading…".to_owned(),
            None if self.listing.entries.is_empty() => "There is no directory in here".to_owned(),
            None if self.place.name().is_empty() => {
                "There is no directory in here, unless it is hidden".to_owned()
            }
            None => "No directory has such a name, unless it is hidden".to_owned(),
        };
        let font = FontId::proportional(TEXT_SIZE);
        let colour = env.theme.ink.dim;
        let painter = ui.painter_at(rect);
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font, colour);
    }

    /// Whether the chosen directory is there, as far as it is known.
    fn exists(&self) -> bool {
        let name: &OsStr = self.place.name();
        let mut entries = self.listing.entries.iter();
        if name.is_empty() {
            self.listing.problem.is_none()
        } else {
            entries.any(|entry| entry.name == name)
        }
    }
}

impl DirectoryDialog {
    /// Draw what is under the list. Returns whether Enter was pressed in a field.
    fn show_options(&mut self, ui: &mut Ui, env: &Env<'_>) -> bool {
        ui.checkbox(&mut self.shows_hidden, "Show hidden directories");
        if let Some(option) = self.words.option {
            ui.checkbox(&mut self.is_option_on, option);
        }
        let directory = self.place.path();
        let file = self.file.as_mut();
        file.is_some_and(|file| file.show(ui, &directory, env))
    }

    /// What is to be known about the choice, and whether it can be made.
    fn judge(&self) -> (&'static str, bool) {
        if self.listing.is_reading() {
            return ("", false);
        }
        match (self.exists(), self.may_be_new) {
            (false, true) => ("This directory is not there yet.", true),
            (false, false) => ("There is no such directory.", false),
            (true, _) => match self.file.as_ref().map(NewFile::obstacle) {
                None | Some(Obstacle::None) => ("", true),
                Some(Obstacle::Unknown) => ("", false),
                Some(Obstacle::NoName) => ("The name of a file cannot hold a /.", false),
                Some(Obstacle::Directory) => ("There is a directory of this name.", false),
                Some(Obstacle::File) => (
                    "There is a file of this name already. Its content will be lost.",
                    true,
                ),
            },
        }
    }

    fn replaces(&self) -> bool {
        let file = self.file.as_ref();
        file.is_some_and(|file| file.obstacle() == Obstacle::File)
    }

    fn finish(&mut self, env: &mut Env<'_>) {
        let directory = self.place.path();
        let chosen = Chosen {
            path: match &self.file {
                Some(file) => directory.join(&file.name),
                None => directory,
            },
            is_option_on: self.is_option_on,
            replaces: self.replaces(),
        };
        if let Some(sequel) = self.sequel.take() {
            sequel(chosen, env);
        }
    }
}

impl Dialog for DirectoryDialog {
    fn title(&self) -> String {
        self.words.title.to_owned()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(WIDTH);
        self.listing.update(self.place.directory(), env);
        let first = match &self.file {
            Some(_) => NewFile::field(),
            None => *FIRST_FIELD,
        };
        focus_once(ui, &mut self.is_new, first);
        let is_entered = self.show_field(ui, env);
        self.show_list(ui, env);
        let is_entered = self.show_options(ui, env) || is_entered;
        let (note, is_possible) = self.judge();
        let replaces = self.replaces();
        let ink = &env.theme.ink;
        let colour = if replaces { ink.warning } else { ink.dim };
        ui.label(RichText::new(note).size(SMALL_TEXT_SIZE).color(colour));
        let confirm = Confirm {
            label: if replaces {
                "Replace"
            } else {
                self.words.confirm
            },
            is_enabled: is_possible,
            is_destructive: replaces,
        };
        let is_entered = is_entered && is_possible && !replaces;
        let clicked = show_buttons(ui, env, confirm);
        match clicked.or(is_entered.then_some(Choice::Confirm)) {
            None => return Step::Stay,
            Some(Choice::Cancel) => {}
            Some(Choice::Confirm) => self.finish(env),
        }
        Step::Close
    }
}

/// Draw what is around the list, and return the room in it.
fn frame_list(ui: &mut Ui, env: &Env<'_>) -> Rect {
    let size = vec2(ui.available_width(), LIST_HEIGHT);
    let (frame, _) = ui.allocate_exact_size(size, Sense::hover());
    let stroke = (1.0, env.theme.surface.border);
    let fill = env.theme.surface.content;
    ui.painter()
        .rect(frame, 4.0, fill, stroke, StrokeKind::Inside);
    frame.shrink(1.0)
}

fn paint(ui: &Ui, row: &ListEntry, entry: &Entry, env: &Env<'_>) {
    let name = entry.name.to_string_lossy();
    row.describe(&name);
    let painter = ui.painter_at(row.rect.intersect(ui.clip_rect()));
    let (fill, ink) = if row.is_selected {
        (Some(env.theme.surface.accent), env.theme.ink.on_accent)
    } else {
        let hovered = row.response.hovered();
        (
            hovered.then_some(env.theme.surface.hovered),
            env.theme.ink.text,
        )
    };
    if let Some(fill) = fill {
        painter.rect_filled(row.rect, 0.0, fill);
    }
    let (left, rest) = row.rect.split_left_right_at_x(row.rect.left() + 34.0);
    Icon::Folder.paint(&painter, left.shrink(7.0), ink);
    let font = |size| FontId::proportional(size);
    let end = line(&painter, rest, &name, font(TEXT_SIZE), ink);
    if entry.is_repository {
        let rest = rest.with_min_x(end + 12.0);
        let ink = ink.gamma_multiply(0.7);
        line(&painter, rest, "repository", font(SMALL_TEXT_SIZE), ink);
    }
}

#[cfg(test)]
mod tests;
