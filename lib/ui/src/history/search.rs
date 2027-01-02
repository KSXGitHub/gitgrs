use crate::{
    bidi::line_field,
    env::Env,
    icon::Icon,
    widget::{describe, hint, icon_button, put_cursor_at_end},
};
use egui::{Align, Id, Key, Layout, Modifiers, RichText, Ui};
use gitgrs_git::{GitError, Repository};
use gitgrs_history::{CommitRow, History, Matches, SearchQuery, search};
use gitgrs_worker::Stream;
use std::{collections::BTreeSet, ops::Bound, sync::Arc};

const WIDTH: f32 = 500.0;

/// Looks for a text in the list of commits.
#[derive(Default)]
pub(crate) struct Search {
    pub(crate) is_open: bool,
    text: String,
    query: Option<Arc<SearchQuery>>,
    found: Found,
    job: Option<Stream<Matches, GitError>>,
    /// Whether more commits may come.
    is_list_loading: bool,
    progress: Progress,
    /// Where the user was when they began to type.
    origin: CommitRow,
    /// Whether to go to the first match once there is one.
    is_seeking: bool,
    wants_focus: bool,
}

/// How far the search is in the chunks of the history.
#[derive(Default)]
struct Progress {
    /// How many a job has been given.
    given: usize,
    /// How many of them have been looked at.
    searched: usize,
}

#[derive(Default)]
struct Found {
    /// The rows that match.
    rows: BTreeSet<CommitRow>,
    /// How many commits could not be read.
    unreadable: usize,
}

impl Found {
    /// Take over what was found in a chunk that begins at the row `first`.
    fn add(&mut self, first: usize, matches: &Matches) {
        let rows = matches.rows.iter();
        let rows = rows.map(|row| CommitRow(first.saturating_add(*row)));
        self.rows.extend(rows);
        self.unreadable = self.unreadable.saturating_add(matches.unreadable);
    }
}

/// What the user asked of the search bar.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct SearchAction {
    pub(crate) step: Option<Step>,
    pub(crate) toggles_filter: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Next,
    Previous,
}

impl Search {
    pub(crate) fn field() -> Id {
        Id::unique("search")
    }

    /// Show the search bar, and start with what has been typed.
    pub(crate) fn open(&mut self, typed: &str, selected: Option<CommitRow>) {
        self.is_open = true;
        self.wants_focus = true;
        self.text.push_str(typed);
        self.edited(selected);
    }

    pub(crate) fn close(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn query(&self) -> Option<&Arc<SearchQuery>> {
        self.query.as_ref()
    }

    /// The rows that match.
    pub(crate) fn found(&self) -> &BTreeSet<CommitRow> {
        &self.found.rows
    }

    fn edited(&mut self, selected: Option<CommitRow>) {
        self.query = SearchQuery::new(&self.text).map(Arc::new);
        self.origin = selected.unwrap_or_default();
        self.restart();
        self.is_seeking = self.query.is_some();
    }

    /// Look at every commit again, because the rows have changed.
    pub(crate) fn restart(&mut self) {
        self.found = Found::default();
        self.job = None;
        self.progress = Progress::default();
    }

    /// Collect what has been found. Returns the row to go to. More commits may follow those of a
    /// list that is loading.
    pub(crate) fn poll(
        &mut self,
        env: &Env<'_>,
        repository: &Repository,
        history: &History,
        is_list_loading: bool,
    ) -> Option<CommitRow> {
        self.is_list_loading = is_list_loading;
        let query = self.query.clone()?;
        if let Some(job) = &mut self.job {
            for matches in job.drain() {
                let searched = &mut self.progress.searched;
                let first = history.first_row(*searched);
                *searched = searched.saturating_add(1);
                self.found.add(first, &matches);
            }
            if job.poll_end().is_some() {
                self.job = None;
            }
        }
        let chunks = history.chunks();
        if self.job.is_none() && self.progress.given < chunks.len() {
            let rest: Vec<_> = chunks.iter().skip(self.progress.given).cloned().collect();
            self.progress = Progress {
                given: chunks.len(),
                searched: self.progress.given,
            };
            let repository = repository.clone();
            self.job = Some(env.spawner.stream(move |cancel, outbox| {
                search(&repository, &rest, &query, cancel, |matches| {
                    outbox.send(matches)
                })
            }));
        }
        self.seek()
    }

    /// Stop going to the first match, because the user has gone somewhere else.
    pub(crate) fn stay(&mut self) {
        self.is_seeking = false;
    }

    /// Whether more may be found.
    fn is_running(&self) -> bool {
        self.job.is_some() || self.is_list_loading
    }

    /// The first match from where the user was, as soon as it is known.
    fn seek(&mut self) -> Option<CommitRow> {
        if !self.is_seeking {
            return None;
        }
        let is_running = self.is_running();
        let next = self.found.rows.range(self.origin..).next();
        let next = next.or_else(|| self.found.rows.first().filter(|_| !is_running));
        let next = next.copied();
        self.is_seeking = next.is_none() && is_running;
        next
    }

    /// The next match after the selected row, or the first one after the last.
    pub(crate) fn step(&self, step: Step, selected: Option<CommitRow>) -> Option<CommitRow> {
        let found = &self.found.rows;
        let Some(row) = selected else {
            return found.first().copied();
        };
        match step {
            Step::Next => {
                let mut after = found.range((Bound::Excluded(row), Bound::Unbounded));
                after.next().or_else(|| found.first()).copied()
            }
            Step::Previous => found
                .range(..row)
                .next_back()
                .or_else(|| found.last())
                .copied(),
        }
    }

    /// Say how many matches there are, and which of them is selected.
    fn summary(&self, selected: Option<CommitRow>) -> String {
        let found = &self.found.rows;
        let count = found.len();
        let position = selected.filter(|row| found.contains(row));
        let position = position.map(|row| found.range(..=row).count());
        let summary = match position {
            _ if self.query.is_none() => String::new(),
            _ if count == 0 && self.is_running() => "Searching…".to_owned(),
            _ if count == 0 => "No commit matches".to_owned(),
            Some(position) => format!("{position} of {count}"),
            None => format!("{count} found"),
        };
        match self.found.unreadable {
            _ if self.is_running() => summary,
            0 => summary,
            1 => format!("{summary}, 1 commit could not be read"),
            unreadable => format!("{summary}, {unreadable} commits could not be read"),
        }
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        env: &Env<'_>,
        selected: Option<CommitRow>,
    ) -> SearchAction {
        let mut action = SearchAction::default();
        // The field would give up the focus on Enter.
        if ui.memory(|memory| memory.has_focus(Self::field())) {
            action.step = pressed_step(ui);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let margin = (ui.available_width() - WIDTH).max(0.0) / 2.0;
            ui.add_space(margin);
            let field = line_field(ui, &mut self.text, Self::field(), |field| {
                let field = field.hint_text("Subject, message, author or ID");
                field.desired_width(WIDTH - 210.0)
            });
            describe(&field, "Search");
            if self.wants_focus {
                field.request_focus();
                put_cursor_at_end(ui, Self::field(), &self.text);
                self.wants_focus = false;
            }
            if field.changed() {
                self.edited(selected);
            }
            ui.add_enabled_ui(!self.found.rows.is_empty(), |ui| {
                let previous = hint("Previous result", "Ctrl+Shift+G");
                if icon_button(ui, Icon::Up, &previous, env.theme).clicked() {
                    action.step = Some(Step::Previous);
                }
                let next = hint("Next result", "Ctrl+G");
                if icon_button(ui, Icon::Down, &next, env.theme).clicked() {
                    action.step = Some(Step::Next);
                }
            });
            action.toggles_filter = ui.button("Filter…").clicked();
            ui.label(RichText::new(self.summary(selected)).color(env.theme.ink.dim));
        });
        action
    }
}

/// The arrows do in the field what the buttons beside it do.
fn pressed_step(ui: &Ui) -> Option<Step> {
    let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
    if pressed(Modifiers::NONE, Key::ArrowUp) || pressed(Modifiers::SHIFT, Key::Enter) {
        return Some(Step::Previous);
    }
    let is_next = pressed(Modifiers::NONE, Key::ArrowDown) || pressed(Modifiers::NONE, Key::Enter);
    is_next.then_some(Step::Next)
}

#[cfg(test)]
mod tests;
