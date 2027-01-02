use super::{open, show_id, show_title};
use crate::{
    Start,
    bidi::copyable,
    diff::{DiffSettings, DiffView},
    env::{Env, WindowCommand},
    notice::sentence,
    split::{Axis, Divider},
    widget::inside,
};
use egui::{Align, Id, Label, Layout, Rect, RichText, TextWrapMode, Ui, vec2};
use gitgrs_git::{Commit, GitResult, RepoPath, Repository, Status};
use gitgrs_settings::Activity;
use gitgrs_text::{spell_controls, spell_controls_in_lines};
use gitgrs_worker::{Cancel, Task};
use std::path::PathBuf;

const HEADER_HEIGHT: f32 = 150.0;
const TITLE_HEIGHT: f32 = 28.0;

/// What has changed inside of a submodule.
pub(in crate::commit) struct DirtyView {
    pub(in crate::commit) path: RepoPath,
    reading: Option<Task<Found, String>>,
    shown: Result<Option<Shown>, String>,
    /// How high the staged changes are on screen.
    height: f32,
}

struct Found {
    url: String,
    repository: Repository,
    work_dir: PathBuf,
    commit: Option<Commit>,
    status: Status,
}

struct Shown {
    url: String,
    work_dir: PathBuf,
    commit: Option<Commit>,
    staged: DiffView,
    unstaged: DiffView,
}

fn read(parent: &Repository, path: &RepoPath, cancel: &Cancel) -> Result<Found, String> {
    let repository = open(parent, path)?;
    let read = || -> GitResult<Found> {
        // A submodule can be without a commit.
        let head = repository.resolve("HEAD".into()).ok();
        let commit = head.map(|head| repository.commit(head)).transpose()?;
        Ok(Found {
            url: url(parent, path),
            status: repository.status(cancel)?,
            work_dir: repository.work_dir()?,
            repository: repository.clone(),
            commit,
        })
    };
    read().map_err(|error| sentence(&error.to_string()))
}

fn url(parent: &Repository, path: &RepoPath) -> String {
    let submodules = parent.submodules().unwrap_or_default();
    let found = submodules
        .into_iter()
        .find(|submodule| submodule.path == *path);
    found.map(|found| found.url.to_string()).unwrap_or_default()
}

impl Shown {
    fn new(found: Found, env: &Env<'_>) -> Self {
        let diff = |name: &str, files| {
            let mut diff = DiffView::new(found.repository.clone()).named(name);
            diff.set_files(files, true, env);
            diff
        };
        Self {
            staged: diff("staged", found.status.staged),
            unstaged: diff("unstaged", found.status.unstaged),
            url: found.url,
            work_dir: found.work_dir,
            commit: found.commit,
        }
    }

    fn show_header(&self, ui: &mut Ui, path: &RepoPath, env: &mut Env<'_>) {
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ui.button("Open").clicked() {
                env.command(WindowCommand::Open(Start {
                    activity: Some(Activity::Commit),
                    ..Start::on(self.work_dir.clone())
                }));
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                show_title(ui, path);
                ui.add(
                    Label::new(spell_controls(&self.url))
                        .selectable(true)
                        .truncate(),
                );
                if let Some(commit) = &self.commit {
                    let subject = &commit.message.subject;
                    copyable(ui, subject, TextWrapMode::Truncate);
                    show_id(ui, &commit.id.to_string(), env);
                }
                let advice = "Its files have changes. Open the submodule to commit them.";
                ui.label(RichText::new(advice).color(env.theme.ink.dim));
            });
        });
    }
}

impl DirtyView {
    pub(in crate::commit) fn new(path: RepoPath, parent: &Repository, env: &Env<'_>) -> Self {
        let mut view = Self {
            path,
            reading: None,
            shown: Ok(None),
            height: 0.0,
        };
        view.read_again(parent, env);
        view
    }

    /// Look at the submodule again. What is shown stays until there is an answer.
    pub(in crate::commit) fn read_again(&mut self, parent: &Repository, env: &Env<'_>) {
        let (parent, path) = (parent.clone(), self.path.clone());
        let job = move |cancel: &Cancel, _: &_| read(&parent, &path, cancel);
        self.reading = Some(env.spawner.spawn(job));
    }

    fn poll(&mut self, env: &Env<'_>) {
        let Some(result) = self.reading.as_mut().and_then(Task::poll) else {
            return;
        };
        self.reading = None;
        self.shown = match result {
            Ok(found) => Ok(Some(Shown::new(found, env))),
            Err(failure) => Err(failure.to_string()),
        };
    }

    pub(in crate::commit) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        env: &mut Env<'_>,
        settings: &DiffSettings<'_>,
    ) {
        self.poll(env);
        let (top, rest) = rect.split_top_bottom_at_y(rect.top() + HEADER_HEIGHT);
        let mut header = inside(ui, top.shrink2(vec2(12.0, 8.0)));
        let shown = match &mut self.shown {
            Ok(Some(shown)) => shown,
            Ok(None) => return show_title(&mut header, &self.path),
            Err(problem) => {
                show_title(&mut header, &self.path);
                header.label(
                    RichText::new(spell_controls_in_lines(problem)).color(env.theme.ink.warning),
                );
                return;
            }
        };
        shown.show_header(&mut header, &self.path, env);
        if self.height <= 0.0 {
            self.height = rest.height() / 2.0;
        }
        let divider = Divider {
            id: Id::unique("submodule"),
            axis: Axis::Vertical,
            least: [120.0, 120.0],
        };
        let (above, below) = divider.split(ui, rest, &mut self.height, env.theme);
        for (rect, title, diff) in [
            (above, "Staged", &mut shown.staged),
            (below, "Unstaged", &mut shown.unstaged),
        ] {
            show_title_of_part(ui, rect, title, diff.file_count());
            let rect = rect.with_min_y(rect.top() + TITLE_HEIGHT);
            diff.show(ui, rect, env, settings);
        }
    }
}

fn show_title_of_part(ui: &mut Ui, rect: Rect, title: &str, count: usize) {
    let (top, _) = rect.split_top_bottom_at_y(rect.top() + TITLE_HEIGHT);
    let title = RichText::new(format!("{title} ({count})")).strong();
    inside(ui, top.shrink2(vec2(12.0, 4.0))).label(title);
}
