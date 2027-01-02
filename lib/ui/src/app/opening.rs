use super::Start;
use crate::{
    env::Env,
    header::{Header, Place},
    notice::Notice,
    repository::{Opened, now},
    workspace::{StartSelection, Workspace},
};
use egui::{Align, Layout, Rect, RichText, Spinner, Ui, UiBuilder, vec2};
use gitgrs_git::{GitError, GitResult, Repository};
use gitgrs_text::spell_controls;
use gitgrs_worker::{JobFailure, Task};
use std::{
    mem,
    path::{Path, PathBuf},
};

/// How many seconds to wait before saying that a repository is being opened.
const PATIENCE: f64 = 0.3;

/// Opens repositories, one at a time. What was on the screen before comes back if that
/// fails.
pub(super) struct Openings {
    /// What the command line says about the first repository.
    start: Start,
    current: Option<Opening>,
}

/// A repository that is being opened.
pub(super) struct Opening {
    path: PathBuf,
    /// When the first frame without a result was drawn.
    since: Option<f64>,
    task: Task<Option<(Opened, StartSelection)>, GitError>,
    is_cancelled: bool,
}

impl Openings {
    pub(super) fn new(start: Start) -> Self {
        Self {
            start,
            current: None,
        }
    }

    /// Open the repository that `find` finds with a path. Nothing happens if it is open
    /// already.
    pub(super) fn start(
        &mut self,
        path: PathBuf,
        find: fn(&Path) -> GitResult<Repository>,
        opened: Option<&Opened>,
        env: &Env<'_>,
    ) {
        let before = opened.map(|opened| opened.repository.location());
        let from = path.clone();
        // A repository that is opened later starts as the preferences say.
        let selection = mem::take(&mut self.start.selection);
        let work_tree = self.start.work_tree.take();
        // On a thread of its own, because a server that is gone can take minutes to fail.
        let task = env.spawner.spawn_waiting(move |_, _| {
            let repository = find(&from)?;
            let repository = match work_tree {
                Some(work_tree) => repository.with_work_dir(&work_tree)?,
                None => repository,
            };
            if Some(repository.location()) == before {
                return Ok(None);
            }
            let opened = Opened::read(repository)?;
            let selection = selection.resolve(&opened);
            Ok(Some((opened, selection)))
        });
        self.current = Some(Opening {
            path,
            since: None,
            task,
            is_cancelled: false,
        });
    }

    /// Take over a repository that has been opened.
    pub(super) fn poll(&mut self, env: &mut Env<'_>) -> Option<Workspace> {
        if let Some(path) = self.start.repository.take() {
            self.start(path, Repository::open, None, env);
        }
        let opening = self.current.as_mut()?;
        if opening.is_cancelled {
            self.current = None;
            return None;
        }
        let result = opening.task.poll()?;
        let path = mem::take(&mut opening.path);
        self.current = None;
        match result {
            Ok(opened) => opened.map(|(opened, selection)| self.show(opened, &selection, env)),
            Err(failure) => {
                let place = env.user.abbreviate(&path);
                let title = match failure {
                    JobFailure::Failed(_) => format!("{place} could not be opened"),
                    _ => "Something in gitgrs went wrong".to_owned(),
                };
                env.report(Notice::warning(title, &failure));
                None
            }
        }
    }

    fn show(&mut self, opened: Opened, selection: &StartSelection, env: &mut Env<'_>) -> Workspace {
        let address = opened.repository.address().to_owned();
        env.files
            .projects
            .update(move |projects| projects.touch(&address, now()));
        let activity = self.start.activity.take();
        let activity = activity.unwrap_or(env.preferences.interface.start_with);
        Workspace::new(opened, activity, selection, env)
    }

    /// Whether a repository is being opened, or about to be.
    pub(super) fn is_busy(&self) -> bool {
        self.start.repository.is_some() || self.current.is_some()
    }

    pub(super) fn progress(&mut self) -> Option<&mut Opening> {
        self.current.as_mut()
    }
}

impl Opening {
    pub(super) fn show(&mut self, ui: &mut Ui, bar: Rect, body: Rect, env: &mut Env<'_>) {
        let header = Header {
            title: "gitgrs",
            subtitle: "",
            place: Place::Projects { end_width: 0.0 },
            is_searching: None,
        };
        header.show(ui, bar, env, &mut |_, _, _| {});
        let now = ui.input(|input| input.time);
        let waited = now - *self.since.get_or_insert(now);
        if waited < PATIENCE {
            #[expect(clippy::cast_possible_truncation, reason = "it is a matter of seconds")]
            ui.ctx()
                .request_repaint_after_secs((PATIENCE - waited) as f32);
            return;
        }
        let rect = Rect::from_center_size(body.center(), vec2(body.width() - 40.0, 130.0));
        let layout = Layout::top_down(Align::Center);
        ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), |ui| {
            ui.add(Spinner::new().size(28.0));
            let text = format!(
                "Opening {}",
                spell_controls(&env.user.abbreviate(&self.path)),
            );
            ui.label(RichText::new(text).color(env.theme.ink.dim));
            self.is_cancelled = ui.button("Cancel").clicked();
        });
    }
}
