//! What there is to commit, and how it gets there.

use crate::{
    bidi::copyable,
    diff::{DiffSettings, DiffView, Offer, Role},
    env::Env,
    notice::Notice,
    operation::{self, Outcome},
    patch,
    repository::Opened,
    split::{Axis, Divider},
    theme::TEXT_SIZE,
};
use bar::{BarAction, BarState};
use egui::{
    Align, Align2, Button, FontId, Id, Key, KeyboardShortcut, Layout, Modifiers, Rect, RichText,
    TextWrapMode, Ui, UiBuilder, vec2,
};
use files::{Item, ItemKind, Section};
use gitgrs_change::{ChangeError, save_stash};
use gitgrs_git::{ChangeKind, GitError, RepoPath};
use gitgrs_text::{spell_controls, spell_controls_in_lines};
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
use strip::Waiting;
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
    waiting: Option<Waiting>,
    work: Work,
    confirmed: (Sender<Change>, Receiver<Change>),
    skips_hooks: bool,
}

/// Finds out what has changed.
#[derive(Default)]
struct Reader {
    job: Option<Task<Survey, GitError>>,
    /// Whether there is an answer already.
    has_read: bool,
    /// Whether something may have happened since the last job started.
    is_outdated: bool,
    /// Why the last job has no answer.
    problem: Option<Notice>,
    /// The directories that the last one was not let into.
    closed: Vec<RepoPath>,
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

/// What a diff can show of some files.
fn offers(chosen: &[&Item]) -> Vec<Offer> {
    let offer = |item: &&Item| {
        let change = item.change()?;
        let is_same_kind = change.kind() != ChangeKind::TypeChanged;
        let has_lines = is_same_kind && !item.is_conflict() && !item.is_submodule();
        let role = match item.kind {
            ItemKind::Conflict { role, .. } => role,
            _ if has_lines => Role::Lines,
            _ => Role::Shown,
        };
        Some(Offer {
            change: Arc::clone(change),
            role,
        })
    };
    chosen.iter().filter_map(offer).collect()
}

impl CommitView {
    pub(crate) fn new(opened: Arc<Opened>) -> Self {
        Self {
            opened,
            reader: Reader {
                is_outdated: true,
                ..Reader::default()
            },
            sidebar: Sidebar::default(),
            detail: Detail::default(),
            waiting: None,
            work: Work::default(),
            confirmed: channel(),
            skips_hooks: false,
        }
    }

    /// Show the repository as it is now.
    pub(crate) fn update(&mut self, opened: Arc<Opened>) {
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
            Err(error) => {
                let root = self.opened.repository.location().root().to_owned();
                let root = env.user.abbreviate(&root);
                let title = format!("The changes in {root} could not be read");
                self.reader.problem = Some(Notice::error(title, &error));
            }
        }
    }

    fn take_over(&mut self, survey: Survey, env: &mut Env<'_>) {
        self.reader.problem = None;
        if self.reader.closed != survey.closed {
            self.reader.closed = survey.closed;
            self.warn_of_closed_directories(env);
        }
        self.waiting = survey.waiting;
        let listing = &mut self.sidebar.listing;
        if mem::replace(&mut self.reader.has_read, true) {
            listing.update(survey.files);
        } else {
            listing.start(survey.files);
        }
        self.doubt_detail(env);
        self.inspect(env);
    }

    fn warn_of_closed_directories(&self, env: &mut Env<'_>) {
        let closed = self.reader.closed.iter().map(RepoPath::to_string);
        let closed: Vec<_> = closed.collect();
        if !closed.is_empty() {
            let title = "Some directories may not be entered, so their files are left out";
            let text = format!("Nothing is known about {}", closed.join(", "));
            env.report(Notice::warning(title, &text));
        }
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
        self.poll(env);
        if let Some(problem) = &self.reader.problem {
            if show_problem(ui, rect, problem, self.reader.job.is_some(), env) {
                self.refresh();
            }
            return;
        }
        let mut sizes = *env.files.window.get();
        let before = sizes;
        let divider = Divider {
            id: Id::unique("commit"),
            axis: Axis::Horizontal,
            least: [120.0, bar::LEAST_WIDTH],
        };
        let (left, right) = divider.split(ui, rect, &mut sizes.staging_sidebar, env.theme);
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
        if let Some(waiting) = self.waiting {
            let (top, rest) = rect.split_top_bottom_at_y(rect.top() + strip::HEIGHT);
            let files = &self.sidebar.listing.files;
            strip::show(ui, top, waiting, files, &self.opened, env);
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
            shows_whole_message: false,
            query: None,
            links: &self.opened.settings.links,
        };
        let files = &self.sidebar.listing.files;
        match &mut self.detail {
            Detail::Nothing if !self.reader.has_read => paint_sentence(ui, rect, "Loading…", env),
            Detail::Nothing if files.is_empty() => {
                paint_sentence(ui, rect, "Nothing has changed", env)
            }
            Detail::Nothing => paint_sentence(ui, rect, "No changes to show", env),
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

/// Say why nothing can be shown. Returns whether the user wants to try again.
fn show_problem(
    ui: &mut Ui,
    rect: Rect,
    problem: &Notice,
    is_reading: bool,
    env: &Env<'_>,
) -> bool {
    ui.painter().rect_filled(rect, 0.0, env.theme.surface.pane);
    let size = vec2((rect.width() - 40.0).min(640.0), 160.0);
    let middle = Rect::from_center_size(rect.center(), size);
    let layout = Layout::top_down(Align::Center);
    let builder = UiBuilder::new().max_rect(middle).layout(layout);
    let shown = ui.scope_builder(builder, |ui| {
        ui.heading(spell_controls(&problem.title));
        let reason = RichText::new(spell_controls_in_lines(&problem.text)).color(env.theme.ink.dim);
        copyable(ui, reason, TextWrapMode::Wrap);
        ui.add_space(8.0);
        let again = Button::new("Try again");
        ui.add_enabled(!is_reading, again).clicked()
    });
    shown.inner
}

/// Write a sentence in the middle of `rect`, and nothing else there.
fn paint_sentence(ui: &Ui, rect: Rect, text: &str, env: &Env<'_>) {
    let font = FontId::proportional(TEXT_SIZE);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, env.theme.surface.pane);
    let ink = env.theme.ink.dim;
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, ink);
}

#[cfg(test)]
mod tests;
