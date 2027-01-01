use crate::{
    env::{Effect, Env},
    notice::Notice,
    operation::Outcome,
};
use egui::{Spinner, Ui};
use gitgrs_change::ChangeResult;
use gitgrs_git::Repository;
use gitgrs_worker::{Cancel, JobFailure, Task};
use std::collections::VecDeque;

/// For how many seconds a change runs before it is shown. Most are over by then.
const PATIENCE: f64 = 0.4;

type Run = dyn FnOnce(&Repository, &Cancel) -> ChangeResult<Outcome> + Send;

/// Something to do with the repository.
pub(super) struct Change {
    /// What is said while it runs.
    title: &'static str,
    failure: &'static str,
    /// Whether the files have to be looked at again afterwards.
    is_harmless: bool,
    run: Box<Run>,
}

/// Changes that are made one after the other, in the background.
#[derive(Default)]
pub(super) struct Work {
    running: Option<Running>,
    waiting: VecDeque<(Repository, Change)>,
}

struct Running {
    title: &'static str,
    failure: &'static str,
    is_harmless: bool,
    /// When it was first seen to run.
    since: Option<f64>,
    /// It has no outcome if it was cancelled.
    task: Task<Option<Outcome>, Notice>,
}

impl Change {
    /// `failure` is the title of what is said if the change fails.
    pub(super) fn new(
        title: &'static str,
        failure: &'static str,
        run: impl FnOnce(&Repository, &Cancel) -> ChangeResult<Outcome> + Send + 'static,
    ) -> Self {
        Self {
            title,
            failure,
            is_harmless: false,
            run: Box::new(run),
        }
    }

    /// Say that the files are afterwards as they were.
    pub(super) fn harmless(mut self) -> Self {
        self.is_harmless = true;
        self
    }
}

impl Work {
    pub(super) fn push(&mut self, repository: &Repository, change: Change, env: &Env<'_>) {
        self.waiting.push_back((repository.clone(), change));
        self.start_next(env);
    }

    pub(super) fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    fn start_next(&mut self, env: &Env<'_>) {
        if self.is_busy() {
            return;
        }
        let Some((repository, change)) = self.waiting.pop_front() else {
            return;
        };
        let Change { run, failure, .. } = change;
        let job = move |cancel: &Cancel, _: &_| match run(&repository, cancel) {
            Ok(outcome) => Ok(Some(outcome)),
            Err(error) if error.is_cancellation() => Ok(None),
            Err(error) => Err(Notice::error(failure, &error)),
        };
        self.running = Some(Running {
            title: change.title,
            failure,
            is_harmless: change.is_harmless,
            since: None,
            task: env.spawner.spawn_writing(job),
        });
    }

    /// Take over what has been done. Returns whether the files may be others now.
    pub(super) fn poll(&mut self, env: &mut Env<'_>) -> bool {
        let Some(running) = &mut self.running else {
            return false;
        };
        let Some(result) = running.task.poll() else {
            return false;
        };
        let is_cancelled = running.task.cancel_token().is_cancelled();
        let has_changed = !running.is_harmless;
        let failure_title = running.failure;
        self.running = None;
        let notice = match result {
            Ok(Some(outcome)) => {
                env.emit(Effect::Settle(failure_title));
                if let Some(sequel) = outcome.sequel {
                    sequel(env);
                }
                self.start_next(env);
                return has_changed;
            }
            Ok(None) => None,
            // It never began.
            Err(JobFailure::Abandoned) if is_cancelled => None,
            Err(JobFailure::Failed(notice)) => Some(notice),
            Err(failure) => Some(Notice::error("Something in gitgrs went wrong", &failure)),
        };
        // What was to follow relied on this one.
        self.waiting.clear();
        if let Some(notice) = notice {
            env.report(notice);
        }
        has_changed
    }

    /// Say what is being done, and offer to stop it, if it takes a while.
    pub(super) fn show(&mut self, ui: &mut Ui) {
        let Some(running) = &mut self.running else {
            return;
        };
        let now = ui.input(|input| input.time);
        let left = PATIENCE - (now - *running.since.get_or_insert(now));
        if left > 0.0 {
            #[expect(clippy::cast_possible_truncation, reason = "it is less than a second")]
            ui.ctx().request_repaint_after_secs(left as f32);
            return;
        }
        ui.add(Spinner::new().size(16.0));
        ui.label(running.title);
        if ui.button("Cancel").clicked() {
            running.task.cancel();
        }
    }
}

#[cfg(test)]
mod tests;
