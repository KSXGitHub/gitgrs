pub(crate) use loader::Loader;
pub(crate) use sidebar::{Row, RowKey, Section};
pub(crate) use table::{CommitTable, Contents, Target, column_title};

use crate::{
    action::{activate, commit_menu, sidebar_menu},
    custom::{Offers, Subject},
    env::{Env, WindowCommand},
    notice::{Notice, sentence},
    repository::{Opened, now},
    split::{Axis, Divider},
    widget::{inside, paint_remark, typed_text},
};
use egui::{Id, Key, KeyboardShortcut, Modifiers, Rect, Response, RichText, Ui, vec2};
use filter::FilterBar;
use gitgrs_git::{CommitId, RefName, WalkOrder, WalkRequest};
use gitgrs_history::HistoryRequest;
use gitgrs_settings::{HistoryPreferences, Orientation};
use gitgrs_worker::JobFailure;
use inspector::Inspector;
use label::labels;
use refs::RefList;
use search::{Search, Step};
use sidebar::tips;
use std::sync::Arc;

mod details;
mod filter;
mod graph;
mod inspector;
mod label;
mod loader;
mod refs;
mod search;
mod sidebar;
mod sidebar_view;
mod table;

/// How high the bar with the two buttons under the sidebar is.
const SWITCHER_HEIGHT: f32 = 50.0;
const SEARCH_HEIGHT: f32 = 46.0;
/// How high the bar is that says that a filter is on.
const REMINDER_HEIGHT: f32 = 32.0;

/// The commits that the selected refs lead to.
pub(crate) struct HistoryView {
    opened: Arc<Opened>,
    refs: RefList,
    loader: Loader,
    table: CommitTable,
    search: Search,
    filter: FilterBar,
    inspector: Inspector,
    offers: Offers,
    selected: Option<Selected>,
    goal: Option<Goal>,
}

/// A commit, and the row it was last seen in.
#[derive(Clone, Copy, Debug)]
struct Selected {
    commit: CommitId,
    row: usize,
}

/// What to select once it has been loaded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Goal {
    /// The one that the selected ref points at, or else the first of the list.
    Newest,
    Commit(CommitId),
}

/// For how many rows a lane may be idle.
fn patience(preferences: &HistoryPreferences) -> Option<u32> {
    let patience = 10_u32.checked_shl(preferences.collapse_patience.get());
    patience.filter(|_| preferences.collapse_lanes)
}

fn walk_order(preferences: &HistoryPreferences) -> WalkOrder {
    if preferences.topological_order {
        WalkOrder::Topology
    } else {
        WalkOrder::Time
    }
}

impl HistoryView {
    pub(crate) fn new(opened: Arc<Opened>, start: RowKey, env: &Env<'_>) -> Self {
        let mut view = Self {
            refs: RefList::new(start, &opened, env),
            loader: Loader::default(),
            table: CommitTable::new(labels(&opened.snapshot)),
            search: Search::default(),
            filter: FilterBar::new(&opened),
            inspector: Inspector::default(),
            offers: Offers::new(env.spawner),
            selected: None,
            goal: None,
            opened,
        };
        view.select_ref(env);
        view
    }

    /// Show the repository as it is now.
    pub(crate) fn update(&mut self, opened: Arc<Opened>, env: &Env<'_>) {
        self.table.labels = labels(&opened.snapshot);
        self.opened = opened;
        self.refs.update(&self.opened, env);
        self.reload(env);
    }

    /// Load the commits of the selected row again, and stay where the user is.
    fn reload(&mut self, env: &Env<'_>) {
        // What is still to be selected goes before what was.
        let selected = self.selected.map(|selected| Goal::Commit(selected.commit));
        self.goal = self.goal.or(selected).or(Some(Goal::Newest));
        self.load(env);
    }

    /// Follow the preferences as soon as they change.
    fn follow_preferences(&mut self, env: &Env<'_>) {
        if self.refs.follow_preferences(&self.opened, env) {
            self.reload(env);
        }
    }

    /// Load the commits of the selected row, and go to the newest.
    fn select_ref(&mut self, env: &Env<'_>) {
        self.goal = Some(Goal::Newest);
        self.load(env);
    }

    fn tips(&self, env: &Env<'_>) -> Vec<CommitId> {
        let with_upstream = env.preferences.history.show_upstream;
        tips(&self.opened.snapshot, self.refs.selected(), with_upstream)
    }

    fn load(&mut self, env: &Env<'_>) {
        let preferences = &env.preferences.history;
        let request = HistoryRequest {
            walk: WalkRequest {
                tips: self.tips(env),
                hidden: Vec::new(),
                order: walk_order(preferences),
            },
            filter: self.filter.filter(self.table.labels.keys().copied()),
            mainline: self.mainline(env),
            patience: patience(preferences),
        };
        let repository = self.opened.repository.clone();
        let range = self.filter.range();
        self.loader.start(env.spawner, repository, request, range);
    }

    /// The commits whose history stays in the first lanes.
    fn mainline(&self, env: &Env<'_>) -> Vec<CommitId> {
        let snapshot = &self.opened.snapshot;
        let commit = |name: &RefName| {
            let mut refs = snapshot.refs.iter();
            refs.find(|reference| reference.name == *name)
                .map(|reference| reference.commit)
        };
        let head = snapshot
            .head
            .commit()
            .filter(|_| env.preferences.history.mainline_head);
        let selected = match self.refs.selected() {
            RowKey::Ref(name) => commit(name),
            _ => None,
        };
        let marked = self.opened.settings.mainline.iter().filter_map(commit);
        marked.chain(head).chain(selected).collect()
    }

    /// Take over what the jobs have found.
    fn poll(&mut self, env: &mut Env<'_>) {
        self.refs.poll();
        let progress = self.loader.poll();
        if progress.is_replaced {
            self.search.restart();
        }
        if progress.is_replaced || progress.has_grown || progress.end.is_some() {
            self.reach_goal(env);
        }
        match &progress.end {
            Some(Err(JobFailure::Failed(error))) if self.filter.range().is_some() => {
                self.filter.problem = sentence(&error.to_string());
            }
            Some(Err(JobFailure::Failed(error))) => {
                env.report(Notice::error("The history could not be read", error));
            }
            _ => {}
        }
        let found = self
            .search
            .poll(env, &self.opened.repository, self.loader.history());
        if let Some(row) = found {
            self.select_row(row, env);
        }
    }

    /// Select what was wanted, if it has been loaded or never will be.
    fn reach_goal(&mut self, env: &Env<'_>) {
        let commit = match (self.goal, self.refs.selected()) {
            (None, _) => return,
            (Some(Goal::Commit(commit)), _) => Some(commit),
            (Some(Goal::Newest), RowKey::Ref(_)) => self.tips(env).first().copied(),
            (Some(Goal::Newest), _) => None,
        };
        let history = self.loader.history();
        let row = match commit {
            Some(commit) => history.position(commit),
            None => Some(0),
        };
        let row = row.or_else(|| (!self.loader.is_loading()).then_some(0));
        let commit = row.and_then(|row| Some((row, history.commit(row)?.id)));
        if let Some((row, commit)) = commit {
            let is_new = self
                .selected
                .is_none_or(|selected| selected.commit != commit);
            self.selected = Some(Selected { commit, row });
            self.goal = None;
            if is_new {
                self.table
                    .scroll
                    .reveal_row(CommitTable::rows(history), row);
            }
        } else if !self.loader.is_loading() {
            self.selected = None;
            self.goal = None;
        }
    }

    /// The row of the selected commit, if the list still has it.
    fn selected_row(&self) -> Option<usize> {
        let selected = self.selected?;
        let commit = self.loader.history().commit(selected.row)?;
        (commit.id == selected.commit).then_some(selected.row)
    }

    fn select_row(&mut self, row: usize, env: &mut Env<'_>) {
        let history = self.loader.history();
        let Some(commit) = history.commit(row) else {
            return;
        };
        let commit = commit.id;
        self.goal = None;
        self.selected = Some(Selected { commit, row });
        self.table
            .scroll
            .reveal_row(CommitTable::rows(history), row);
        env.command(WindowCommand::SetPrimarySelection(commit.to_string()));
    }

    pub(crate) fn is_searching(&self) -> bool {
        self.search.is_open
    }

    /// Show or hide the search bar.
    pub(crate) fn toggle_search(&mut self, ui: &Ui) {
        if self.search.is_open {
            self.search.close();
            self.filter.is_open = false;
            ui.memory_mut(|memory| memory.request_focus(Id::unique("commits")));
        } else {
            self.search.open("", self.selected_row());
        }
    }

    /// Draw the view in `rect`.
    pub(crate) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        if !env.is_blocked {
            self.react_to_keys(ui, env);
        }
        self.follow_preferences(env);
        self.poll(env);
        let rect = self.show_bars(ui, rect, env);
        let mut sizes = *env.files.window.get();
        let before = sizes;
        let theme = env.theme;
        let divider = |name, axis, least| Divider {
            id: Id::unique("history").with(name),
            axis,
            least,
        };
        let beside_sidebar = divider("sidebar", Axis::Horizontal, [120.0, 240.0]);
        let (sidebar, rest) = beside_sidebar.split(ui, rect, &mut sizes.history_sidebar, theme);
        let (list, details) = match env.preferences.interface.orientation {
            Orientation::Horizontal => {
                let beside_details = divider("details", Axis::Horizontal, [240.0, 240.0]);
                let (details, list) = beside_details.split(ui, rest, &mut sizes.details, theme);
                (list, details)
            }
            Orientation::Vertical => {
                let under_list = divider("list", Axis::Vertical, [120.0, 120.0]);
                under_list.split(ui, rest, &mut sizes.list, theme)
            }
        };
        if sizes != before {
            env.files.window.update(move |window| *window = sizes);
        }
        self.show_sidebar(ui, sidebar, env);
        self.show_list(ui, list, env);
        if let Some(problem) = self.offers.take_problem() {
            env.report(problem);
        }
        let commit = self.selected.map(|selected| selected.commit);
        self.inspector.show(ui, details, commit, &self.opened, env);
    }

    /// What the actions of the configuration can be about.
    pub(crate) fn subjects(&self) -> impl Iterator<Item = Subject> {
        let reference = match self.refs.selected() {
            RowKey::Ref(name) => Some(Subject::Ref(name.clone())),
            _ => None,
        };
        let commit = self
            .selected
            .map(|selected| Subject::Commit(selected.commit));
        reference.into_iter().chain(commit)
    }

    fn react_to_keys(&mut self, ui: &Ui, env: &mut Env<'_>) {
        // It comes first, because the keys that go from change to change lead out of it.
        self.inspector.react_to_keys(ui);
        let pressed = |modifiers, key| {
            let shortcut = KeyboardShortcut::new(modifiers, key);
            ui.input_mut(|input| input.consume_shortcut(&shortcut))
        };
        let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let step = if pressed(command_shift, Key::G) {
            Some(Step::Previous)
        } else {
            pressed(Modifiers::COMMAND, Key::G).then_some(Step::Next)
        };
        self.step(step, env);
        if pressed(command_shift, Key::F) {
            self.filter.is_open ^= true;
        } else if pressed(Modifiers::COMMAND, Key::F) {
            self.toggle_search(ui);
        }
        let typed = typed_text(ui);
        if !typed.is_empty() {
            self.search.open(&typed, self.selected_row());
        }
        let focus = |name| ui.memory_mut(|memory| memory.request_focus(Id::unique(name)));
        if pressed(Modifiers::ALT, Key::ArrowUp) {
            focus("commits");
        }
        if pressed(Modifiers::ALT, Key::ArrowLeft) {
            focus("sidebar");
        }
        if pressed(Modifiers::ALT, Key::ArrowRight) {
            if ui.memory(|memory| memory.has_focus(Id::unique("sidebar"))) {
                focus("commits");
            } else {
                self.inspector.take_focus(ui);
            }
        }
    }

    fn step(&mut self, step: Option<Step>, env: &mut Env<'_>) {
        let row = step.and_then(|step| self.search.step(step, self.selected_row()));
        if let Some(row) = row {
            self.select_row(row, env);
        }
    }

    /// Draw the search bar and the filter bar if they are open. Returns what they leave.
    fn show_bars(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) -> Rect {
        let mut rect = rect;
        if self.search.is_open {
            let (bar, rest) = rect.split_top_bottom_at_y(rect.top() + SEARCH_HEIGHT);
            self.show_search(ui, bar, env);
            rect = rest;
        }
        if self.filter.is_open {
            let (bar, rest) = rect.split_top_bottom_at_y(rect.top() + filter::HEIGHT);
            ui.painter().rect_filled(bar, 0.0, env.theme.surface.pane);
            let margin = vec2(12.0, 6.0);
            self.filter.show(&mut inside(ui, bar.shrink2(margin)), env);
            rect = rest;
        } else if self.filter.is_active() {
            let (bar, rest) = rect.split_top_bottom_at_y(rect.top() + REMINDER_HEIGHT);
            self.show_reminder(ui, bar, env);
            rect = rest;
        }
        if self.filter.apply(ui, &self.opened, env) {
            self.reload(env);
        }
        rect
    }

    /// Say that the list does not hold every commit.
    fn show_reminder(&mut self, ui: &mut Ui, rect: Rect, env: &Env<'_>) {
        ui.painter()
            .rect_filled(rect, 0.0, env.theme.surface.selected);
        let mut ui = inside(ui, rect.shrink2(vec2(12.0, 4.0)));
        ui.horizontal(|ui| {
            let text = if self.loader.is_loading() {
                format!("Filtering, {} commits examined", self.loader.examined())
            } else {
                "A filter leaves out some commits".to_owned()
            };
            ui.label(RichText::new(text).color(env.theme.ink.text));
            self.filter.is_open |= ui.button("Change").clicked();
            if ui.button("Clear").clicked() {
                self.filter.clear();
            }
        });
    }

    fn show_search(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        ui.painter().rect_filled(rect, 0.0, env.theme.surface.pane);
        let mut bar = inside(ui, rect.shrink2(vec2(12.0, 6.0)));
        let action = self.search.show(&mut bar, env, self.selected_row());
        self.step(action.step, env);
        self.filter.is_open ^= action.toggles_filter;
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.toggle_search(ui);
        }
    }

    fn show_sidebar(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        ui.painter().rect_filled(rect, 0.0, env.theme.surface.pane);
        let (list, switch) = rect.split_top_bottom_at_y(rect.bottom() - SWITCHER_HEIGHT);
        let offers = &mut self.offers;
        let mut chosen = None;
        let menu = |row: &Row, response: &Response| {
            if let Some(action) = sidebar_menu(response, row, &self.opened, offers) {
                chosen = Some(action);
            }
        };
        let done = self.refs.show(ui, list, &self.opened, env, menu);
        if done.selected.is_some() {
            self.select_ref(env);
        }
        let activated = done.activated.as_ref();
        let activated = activated.and_then(|row| activate(row, &self.opened));
        if let Some(action) = chosen.or(activated) {
            action.perform(&self.opened, env);
        }
        self.inspector.show_switcher(ui, switch, env);
    }

    fn show_list(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        ui.painter()
            .rect_filled(rect, 0.0, env.theme.surface.content);
        let contents = Contents {
            history: self.loader.history(),
            columns: &env.preferences.general.columns,
            has_titles: env.preferences.general.show_column_headers,
            selected: self.selected_row(),
            found: self.search.found(),
            now: now(),
            theme: env.theme,
        };
        let offers = &mut self.offers;
        let mut chosen = None;
        let columns = &env.preferences.general.columns;
        let menu = |target: Target<'_>, response: &Response| {
            if let Some(action) = commit_menu(response, target, &self.opened, columns, offers) {
                chosen = Some(action);
            }
        };
        let action = self.table.show(ui, rect, &contents, menu);
        if let Some(action) = chosen {
            action.perform(&self.opened, env);
        }
        if let Some(row) = action.selected {
            self.select_row(row, env);
        }
        let is_empty = self.loader.history().row_count() == 0 && !self.loader.is_loading();
        if is_empty && self.opened.snapshot.refs.is_empty() {
            paint_remark(ui, rect, "There are no commits yet", env.theme);
        } else if is_empty && self.filter.is_active() {
            paint_remark(ui, rect, "No commit passes the filter", env.theme);
        }
    }
}

#[cfg(test)]
mod tests;
