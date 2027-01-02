//! What is shown about a submodule that is at another commit than before.

pub(super) use dirty::DirtyView;

use crate::{
    bidi::copyable,
    diff::{DiffSettings, DiffView},
    env::Env,
    history::{Change, CommitTable, Contents, Loader, Seen},
    notice::sentence,
    repository::now,
    split::{Axis, Divider},
    theme::SMALL_TEXT_SIZE,
    widget::inside,
};
use egui::{FontId, Id, Label, Rect, RichText, TextWrapMode, Ui, vec2};
use gitgrs_git::{
    CommitId, FileChange, GitError, GitResult, RepoPath, Repository, Source, WalkRequest,
};
use gitgrs_history::{CommitFilter, CommitRow, HistoryRequest};
use gitgrs_settings::Column;
use gitgrs_worker::{Cancel, Task};
use std::collections::BTreeSet;

mod dirty;

const HEADER_HEIGHT: f32 = 92.0;
/// How high the list is until the user changes that.
const LIST_HEIGHT: f32 = 300.0;
const TITLE_SIZE: f32 = 16.0;
const COLUMNS: [Column; 3] = [Column::Subject, Column::AuthorName, Column::AuthorDate];

/// The commits that a submodule moves over.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Move {
    pub(super) path: RepoPath,
    from: Option<CommitId>,
    to: Option<CommitId>,
}

/// The commits between the two that a submodule is at, and what they change.
pub(super) struct MoveView {
    pub(super) shown: Move,
    opening: Option<Task<Repository, String>>,
    repository: Option<Repository>,
    commits: Loader,
    table: CommitTable,
    list_height: f32,
    selected: Option<CommitRow>,
    comparing: Option<Task<Vec<FileChange>, GitError>>,
    diff: Option<DiffView>,
    /// Why there is less to see than there should be.
    problem: Option<String>,
}

impl Move {
    /// The move of a submodule, if that is what the change is.
    pub(super) fn of(path: &RepoPath, change: &FileChange) -> Option<Self> {
        let commit = |version: &Option<gitgrs_git::FileVersion>| match version.as_ref()?.source {
            Source::Commit(commit) => Some(commit),
            Source::Blob(_) | Source::WorkDir => None,
        };
        let (from, to) = (commit(&change.old), commit(&change.new));
        let is_submodule = from.is_some() || to.is_some();
        is_submodule.then(|| Self {
            path: path.clone(),
            from,
            to,
        })
    }
}

/// Open the submodule, or say why there is nothing to see of it.
fn open(repository: &Repository, path: &RepoPath) -> Result<Repository, String> {
    let opened = repository.open_submodule(path);
    let opened = opened.map_err(|error| sentence(&error.to_string()))?;
    opened.ok_or_else(|| "The submodule has not been cloned".to_owned())
}

/// What the files of the submodule were changed to by the commits up to `to`.
fn compare(
    repository: &Repository,
    from: Option<CommitId>,
    to: CommitId,
    cancel: &Cancel,
) -> GitResult<Vec<FileChange>> {
    let old = match from {
        Some(commit) => repository.commit(commit)?.tree,
        None => repository.empty_tree(),
    };
    repository.tree_changes(old, repository.commit(to)?.tree, cancel)
}

impl MoveView {
    pub(super) fn new(shown: Move, parent: &Repository, env: &Env<'_>) -> Self {
        let (parent, path) = (parent.clone(), shown.path.clone());
        let opening = env.spawner.spawn(move |_, _| open(&parent, &path));
        Self {
            shown,
            opening: Some(opening),
            repository: None,
            commits: Loader::default(),
            table: CommitTable::default(),
            list_height: LIST_HEIGHT,
            selected: None,
            comparing: None,
            diff: None,
            problem: None,
        }
    }

    fn poll(&mut self, env: &Env<'_>) {
        if let Some(result) = self.opening.as_mut().and_then(Task::poll) {
            self.opening = None;
            match result {
                Ok(repository) => self.list(repository, env),
                Err(failure) => self.problem = Some(failure.to_string()),
            }
        }
        let progress = self.commits.poll(&Seen::default());
        if let Some(Err(failure)) = &progress.end {
            self.problem = Some(sentence(&failure.to_string()));
        }
        let is_first = progress.is_replaced || progress.has_grown;
        if is_first
            && self.selected.is_none()
            && self.commits.history().commit(CommitRow::FIRST).is_some()
        {
            self.select(CommitRow::FIRST, env);
        } else if matches!(progress.end, Some(Ok(()))) && self.selected.is_none() {
            // The submodule went back, so there are no new commits.
            self.compare_with(self.shown.to, env);
        }
        if let Some(result) = self.comparing.as_mut().and_then(Task::poll) {
            self.comparing = None;
            match (result, &mut self.diff) {
                (Ok(files), Some(diff)) => {
                    let is_open = files.len() == 1;
                    diff.set_files(files, is_open, env);
                }
                (Ok(_), None) => {}
                (Err(failure), _) => self.problem = Some(sentence(&failure.to_string())),
            }
        }
    }

    /// List the commits that the submodule has gained.
    fn list(&mut self, repository: Repository, env: &Env<'_>) {
        self.repository = Some(repository.clone());
        let request = HistoryRequest {
            walk: WalkRequest {
                tips: self.shown.to.into_iter().collect(),
                hidden: self.shown.from.into_iter().collect(),
                ..WalkRequest::default()
            },
            filter: CommitFilter::default(),
            mainline: Vec::new(),
            patience: None,
        };
        self.commits
            .start(env.spawner, repository, request, None, Change::Other);
    }

    fn select(&mut self, row: CommitRow, env: &Env<'_>) {
        let commit = self.commits.history().commit(row);
        let commit = commit.map(|commit| commit.id);
        self.selected = Some(row);
        self.compare_with(commit, env);
    }

    fn compare_with(&mut self, commit: Option<CommitId>, env: &Env<'_>) {
        let (Some(repository), Some(to)) = (self.repository.clone(), commit) else {
            return;
        };
        self.diff = Some(DiffView::new(repository.clone()));
        let from = self.shown.from;
        let job = move |cancel: &Cancel, _: &_| compare(&repository, from, to, cancel);
        self.comparing = Some(env.spawner.spawn(job));
    }

    /// Draw the view. Returns the commit that was double-clicked, with its first parent.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        env: &mut Env<'_>,
        settings: &DiffSettings<'_>,
    ) -> Option<(CommitId, Option<CommitId>)> {
        self.poll(env);
        let (top, rest) = rect.split_top_bottom_at_y(rect.top() + HEADER_HEIGHT);
        self.show_header(ui, top, env);
        let height = &mut self.list_height;
        let divider = Divider {
            id: Id::unique("submodule"),
            axis: Axis::Vertical,
            least: [120.0, 120.0],
        };
        let (list, details) = divider.split(ui, rest, height, env.theme);
        let painter = ui.painter();
        painter.rect_filled(list, 0.0, env.theme.surface.content);
        let found = BTreeSet::new();
        let contents = Contents {
            history: self.commits.history(),
            columns: &COLUMNS,
            has_titles: false,
            selected: self.selected,
            found: &found,
            now: now(),
            theme: env.theme,
        };
        let action = self.table.show(ui, list, &contents, |_, _| {});
        if let Some(row) = action.selected {
            self.select(row, env);
        }
        if let Some(diff) = &mut self.diff {
            diff.show(ui, details, env, settings);
        }
        let activated = self.commits.history().commit(action.activated?)?;
        Some((activated.id, activated.parents.first().copied()))
    }

    /// What is special about the move, if anything is.
    fn remark(&self) -> Option<&str> {
        let is_empty = self.commits.history().row_count() == 0;
        let is_done = self.opening.is_none() && !self.commits.is_loading();
        match (&self.problem, self.shown.from, self.shown.to) {
            (Some(problem), ..) => Some(problem),
            (None, _, None) => Some("The submodule was removed"),
            (None, None, Some(_)) => Some("The submodule was added"),
            _ if is_done && is_empty => Some("The submodule goes back to an earlier commit"),
            _ => None,
        }
    }

    fn show_header(&self, ui: &mut Ui, rect: Rect, env: &Env<'_>) {
        let mut ui = inside(ui, rect.shrink2(vec2(12.0, 8.0)));
        ui.spacing_mut().item_spacing.y = 4.0;
        show_title(&mut ui, &self.shown.path);
        let id = |commit: Option<CommitId>| match commit {
            Some(commit) => commit.to_string(),
            None => "none".to_owned(),
        };
        for (label, commit) in [("From", self.shown.from), ("To", self.shown.to)] {
            show_id(&mut ui, &format!("{label} {}", id(commit)), env);
        }
        if let Some(remark) = self.remark() {
            ui.label(RichText::new(remark).color(env.theme.ink.warning));
        }
    }
}

fn show_title(ui: &mut Ui, path: &RepoPath) {
    let title = RichText::new(path.to_string()).size(TITLE_SIZE).strong();
    copyable(ui, title, TextWrapMode::Truncate);
}

fn show_id(ui: &mut Ui, text: &str, env: &Env<'_>) {
    let font = FontId::monospace(SMALL_TEXT_SIZE);
    let text = RichText::new(text).font(font).color(env.theme.ink.dim);
    ui.add(Label::new(text).selectable(true).truncate());
}

#[cfg(test)]
mod tests;
