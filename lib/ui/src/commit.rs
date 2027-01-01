//! What there is to commit, and how it gets there.

use crate::{
    diff::{DiffSettings, DiffView, Offer},
    env::Env,
    notice::Notice,
    operation::{self, Outcome},
    patch,
    repository::Opened,
    split::{Axis, split},
    theme::TEXT_SIZE,
};
use bar::{BarAction, BarState};
use egui::{Align2, FontId, Id, Key, KeyboardShortcut, Modifiers, Rect, Ui};
use files::{Item, Section};
use gitgrs_change::{ChangeError, Unfinished, save_stash};
use gitgrs_git::{ChangeKind, GitError};
use gitgrs_worker::Task;
use lines::LineAction;
use menu::{Request, has_patch};
use request::{Answer, answer, change_lines, doubt_lines, record};
use sidebar::Sidebar;
use std::{
    mem,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
};
use submodule::{DirtyView, Move, MoveView};
use survey::Survey;
use work::{Change, Work};

mod bar;
mod choice;
mod dialog;
mod files;
mod lines;
mod listing;
mod menu;
mod request;
mod sidebar;
mod strip;
mod submodule;
mod survey;
mod work;

/// The activity in which changes are staged and committed.
pub(crate) struct CommitView {
    opened: Arc<Opened>,
    reader: Reader,
    sidebar: Sidebar,
    detail: Detail,
    unfinished: Option<Unfinished>,
    work: Work,
    confirmed: (Sender<Change>, Receiver<Change>),
    skips_hooks: bool,
    /// Whether the repository has no files of its own.
    is_bare: bool,
}

/// Finds out what has changed.
#[derive(Default)]
struct Reader {
    job: Option<Task<Survey, GitError>>,
    /// Whether there is an answer already.
    has_read: bool,
    /// Whether something may have happened since the last job started.
    is_outdated: bool,
    /// Whether the window had the focus in the last frame.
    was_focused: bool,
}

/// What is shown about the chosen files.
#[derive(Default)]
enum Detail {
    #[default]
    Nothing,
    Diff {
        section: Section,
        offers: Vec<Offer>,
        view: Box<DiffView>,
    },
    Move(Section, Box<MoveView>),
    DirtySubmodule(Box<DirtyView>),
}

fn is_bare(opened: &Opened) -> bool {
    opened.repository.location().work_dir.is_none()
}

/// What a diff can show of some files.
fn offers(chosen: &[&Item]) -> Vec<Offer> {
    let offer = |item: &&Item| {
        let change = item.change()?;
        let is_same_kind = change.kind() != ChangeKind::TypeChanged;
        Some(Offer {
            change: Arc::clone(change),
            has_lines: is_same_kind && !item.is_conflict() && !item.is_submodule(),
        })
    };
    chosen.iter().filter_map(offer).collect()
}

impl CommitView {
    pub(crate) fn new(opened: Arc<Opened>) -> Self {
        Self {
            is_bare: is_bare(&opened),
            opened,
            reader: Reader {
                is_outdated: true,
                ..Reader::default()
            },
            sidebar: Sidebar::default(),
            detail: Detail::default(),
            unfinished: None,
            work: Work::default(),
            confirmed: channel(),
            skips_hooks: false,
        }
    }

    /// Show the repository as it is now.
    pub(crate) fn update(&mut self, opened: Arc<Opened>) {
        self.is_bare = is_bare(&opened);
        self.opened = opened;
        self.refresh();
    }

    /// Look at the files again, the next time that they are shown.
    pub(crate) fn refresh(&mut self) {
        self.reader.is_outdated = true;
    }

    fn poll(&mut self, env: &mut Env<'_>) {
        for change in self.confirmed.1.try_iter() {
            self.work.push(&self.opened.repository, change, env);
        }
        if self.work.poll(env) {
            // What is being read is about the time before the change.
            self.reader.job = None;
            self.refresh();
            if let Detail::Diff { view, .. } = &mut self.detail {
                view.clear_picks();
            }
        }
        let reader = &mut self.reader;
        let has_returned = env.window.is_focused && !reader.was_focused;
        reader.was_focused = env.window.is_focused;
        // Other programs change files while the window is in the background.
        reader.is_outdated |= has_returned;
        // A job that is already reading goes on, because a steady stream of changes would
        // otherwise keep every one from finishing.
        if reader.job.is_none() && mem::take(&mut reader.is_outdated) {
            let repository = self.opened.repository.clone();
            let job = move |cancel: &_, _: &_| Survey::read(&repository, cancel);
            reader.job = Some(env.spawner.spawn(job));
        }
        let Some(result) = reader.job.as_mut().and_then(Task::poll) else {
            return;
        };
        reader.job = None;
        match result {
            Ok(survey) => self.take_over(survey, env),
            Err(error) => env.report(Notice::error("The changes could not be read", &error)),
        }
    }

    fn take_over(&mut self, survey: Survey, env: &Env<'_>) {
        self.unfinished = survey.unfinished;
        let listing = &mut self.sidebar.listing;
        if mem::replace(&mut self.reader.has_read, true) {
            listing.update(survey.files);
        } else {
            listing.start(survey.files);
        }
        self.doubt_detail(env);
        self.inspect(env);
    }

    /// Have what is shown about the chosen files read again.
    fn doubt_detail(&mut self, env: &Env<'_>) {
        match &mut self.detail {
            Detail::Diff { offers, .. } => offers.clear(),
            Detail::DirtySubmodule(view) => view.read_again(&self.opened.repository, env),
            // It is named by commits, which do not change.
            Detail::Move(..) | Detail::Nothing => {}
        }
    }

    /// Show the chosen files.
    fn inspect(&mut self, env: &Env<'_>) {
        let listing = &self.sidebar.listing;
        let chosen_section = listing.choice.section;
        let chosen = listing.chosen();
        if let [item] = chosen.as_slice()
            && item.is_submodule()
        {
            let item = (*item).clone();
            self.inspect_submodule(chosen_section, &item, env);
            return;
        }
        let wanted = offers(&chosen);
        if wanted.is_empty() {
            self.detail = Detail::Nothing;
            return;
        }
        match &mut self.detail {
            Detail::Diff {
                section,
                offers,
                view,
            } if *section == chosen_section => {
                if *offers != wanted {
                    offers.clone_from(&wanted);
                    view.offer(wanted, env);
                }
            }
            _ => {
                let mut view = Box::new(DiffView::new(self.opened.repository.clone()));
                view.offer(wanted.clone(), env);
                self.detail = Detail::Diff {
                    section: chosen_section,
                    offers: wanted,
                    view,
                };
            }
        }
    }

    fn inspect_submodule(&mut self, section: Section, item: &Item, env: &Env<'_>) {
        let repository = &self.opened.repository;
        let wanted = item.change();
        let wanted = wanted.and_then(|change| Move::of(&item.path, change));
        match (wanted, &self.detail) {
            (Some(wanted), Detail::Move(shown, view))
                if *shown == section && view.shown == wanted => {}
            (Some(wanted), _) => {
                let view = MoveView::new(wanted, repository, env);
                self.detail = Detail::Move(section, Box::new(view));
            }
            (None, Detail::DirtySubmodule(view)) if view.path == item.path => {}
            (None, _) => {
                let view = DirtyView::new(item.path.clone(), repository, env);
                self.detail = Detail::DirtySubmodule(Box::new(view));
            }
        }
    }

    /// Draw the activity in `rect`.
    pub(crate) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        if self.is_bare {
            let text = "This repository is bare, so there are no files to commit";
            return say(ui, rect, text, env);
        }
        self.poll(env);
        let mut sizes = *env.files.window.get();
        let before = sizes;
        let id = Id::unique("commit");
        let width = &mut sizes.staging_sidebar;
        let (left, right) = split(ui, id, rect, Axis::Horizontal, width, env.theme);
        if sizes != before {
            env.files.window.update(move |window| *window = sizes);
        }
        let request = self.shortcut(ui, env);
        let is_reading = self.reader.job.is_some();
        let action = self.sidebar.show(ui, left, is_reading, env.theme);
        if action.has_changed {
            self.inspect(env);
        }
        self.show_right(ui, right, env);
        if let Some(request) = request.or(action.request) {
            self.react(request, env);
        }
    }

    /// The shortcuts for whole files, which a dialog or a text field takes for itself.
    fn shortcut(&mut self, ui: &Ui, env: &Env<'_>) -> Option<Request> {
        let is_covered = ui.memory(|memory| memory.top_modal_layer().is_some());
        if is_covered {
            return None;
        }
        let pressed = |modifiers, key| {
            let shortcut = KeyboardShortcut::new(modifiers, key);
            ui.input_mut(|input| input.consume_shortcut(&shortcut))
        };
        if pressed(Modifiers::COMMAND, Key::F) {
            Sidebar::focus_filter(ui);
        }
        if pressed(Modifiers::COMMAND, Key::Enter) && !self.work.is_busy() {
            self.commit(env);
        }
        if ui.ctx().text_edit_focused() {
            return None;
        }
        if let Detail::Diff { view, .. } = &mut self.detail {
            view.react_to_keys(ui);
        }
        let requests = [
            (Key::S, Request::Stage),
            (Key::U, Request::Unstage),
            (Key::D, Request::Discard),
            (Key::E, Request::Edit),
        ];
        let mut requests = requests.into_iter();
        let found = requests.find(|(key, _)| pressed(Modifiers::COMMAND, *key));
        found.map(|(_, request)| request)
    }

    /// Do something with the chosen files, if it makes sense for them.
    fn react(&mut self, request: Request, env: &mut Env<'_>) {
        let listing = &self.sidebar.listing;
        let section = listing.choice.section;
        let chosen = listing.chosen();
        if !request.is_possible(section, &chosen) {
            return;
        }
        if request == Request::CreatePatch {
            let patched = chosen.iter().filter(|item| has_patch(item));
            let changes = patched.filter_map(|item| item.change());
            let repository = self.opened.repository.clone();
            return patch::save_changes(repository, changes.cloned().collect(), env);
        }
        match answer(request, section, &chosen, env) {
            Answer::Do(change) => self.work.push(&self.opened.repository, change, env),
            Answer::Ask(doubt) => doubt.ask(self.confirmed.0.clone(), env),
            Answer::Done => {}
        }
    }

    fn show_right(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        ui.painter().rect_filled(rect, 0.0, env.theme.surface.pane);
        let (mut rect, bar) = rect.split_top_bottom_at_y(rect.bottom() - bar::HEIGHT);
        if let Some(unfinished) = self.unfinished {
            let (top, rest) = rect.split_top_bottom_at_y(rect.top() + strip::HEIGHT);
            let files = &self.sidebar.listing.files;
            strip::show(ui, top, unfinished, files, &self.opened, env);
            rect = rest;
        }
        self.show_detail(ui, rect, env);
        let listing = &self.sidebar.listing;
        let state = BarState {
            section: listing.choice.section,
            has_picks: match &self.detail {
                Detail::Diff { view, .. } => view.has_picks(),
                _ => false,
            },
            can_stash: listing.files.can_be_stashed(),
            work: &mut self.work,
            skips_hooks: &mut self.skips_hooks,
        };
        match state.show(ui, bar, env) {
            None => {}
            Some(BarAction::Stash) => self.stash(env),
            Some(BarAction::Lines(action)) => self.change_lines(action, env),
            Some(BarAction::Commit) => self.commit(env),
        }
    }

    fn show_detail(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        let preferences = &env.preferences.staging;
        let settings = DiffSettings {
            text: preferences.text,
            mode: preferences.mode,
            ignores_whitespace: false,
            marks_parts: env.preferences.diff.mark_within_lines,
            shows_whole_file: false,
            links: &self.opened.settings.links,
        };
        let files = &self.sidebar.listing.files;
        match &mut self.detail {
            Detail::Nothing if !self.reader.has_read => say(ui, rect, "Loading…", env),
            Detail::Nothing if files.is_empty() => say(ui, rect, "Nothing has changed", env),
            Detail::Nothing => say(ui, rect, "No changes to show", env),
            Detail::Diff { view, .. } => view.show(ui, rect, env, &settings),
            Detail::DirtySubmodule(view) => view.show(ui, rect, env, &settings),
            Detail::Move(section, view) => {
                let section = *section;
                let activated = view.show(ui, rect, env, &settings);
                let path = view.shown.path.clone();
                if let Some((commit, parent)) = activated {
                    // Staging goes up to a commit, and unstaging back to the one before.
                    let commit = match section {
                        Section::Staged => parent,
                        _ => Some(commit),
                    };
                    let change = record(path, commit);
                    self.work.push(&self.opened.repository, change, env);
                }
            }
        }
    }

    fn change_lines(&mut self, action: LineAction, env: &mut Env<'_>) {
        let Detail::Diff { view, .. } = &self.detail else {
            return;
        };
        let files = view.picked();
        if action == LineAction::Discard {
            doubt_lines(files).ask(self.confirmed.0.clone(), env);
        } else {
            let change = change_lines(action, files);
            self.work.push(&self.opened.repository, change, env);
        }
    }

    /// Open the dialog for a commit.
    fn commit(&mut self, env: &Env<'_>) {
        let change = dialog::prepare(self.skips_hooks);
        self.work.push(&self.opened.repository, change, env);
    }

    fn stash(&self, env: &mut Env<'_>) {
        let repository = self.opened.repository.clone();
        operation::start("Stash changes", env, move |cancel, _| {
            match save_stash(&repository, None, cancel) {
                Ok(_) => Ok(Outcome::done("Your changes are in the newest stash.")),
                Err(ChangeError::Cancelled) => Ok(Outcome::default()),
                Err(error) => Err(Notice::error("Failed to stash changes", &error)),
            }
        });
    }
}

/// Write a sentence in the middle of `rect`.
fn say(ui: &Ui, rect: Rect, text: &str, env: &Env<'_>) {
    let font = FontId::proportional(TEXT_SIZE);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, env.theme.surface.pane);
    let ink = env.theme.ink.dim;
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, ink);
}

#[cfg(test)]
mod tests;
