use super::because;
use crate::{
    dialog::Question,
    env::Env,
    notice::{Notice, sentence},
    operation::{self, Outcome},
};
use gitgrs_change::{ChangeError, ChangeResult, Collisions, HookOutcome, LocalChange, save_stash};
use gitgrs_git::Repository;
use gitgrs_worker::{Cancel, Task};
use std::sync::Arc;

const STASHED: &str = "Your changes are in the newest stash.";

type Run = dyn Fn(&Repository, &Cancel) -> ChangeResult<Outcome> + Send + Sync;

/// A change that may touch files of the user.
#[derive(Clone)]
pub(super) struct Job {
    pub(super) title: String,
    /// What to say above the reason if it fails.
    pub(super) failure: &'static str,
    pub(super) repository: Repository,
    pub(super) run: Arc<Run>,
}

impl Job {
    /// Run it. If changes of the user are in the way, offer to set them aside.
    pub(super) fn start(self, env: &mut Env<'_>) {
        let again = self.clone();
        operation::start(self.title, env, move |cancel, _| {
            match (self.run)(&self.repository, cancel) {
                Err(error) if can_be_stashed(&error) => {
                    let text = error.to_string();
                    Ok(Outcome::then(move |env| again.offer_stash(&text, env)))
                }
                Err(ChangeError::Cancelled) => Ok(Outcome::default()),
                result => result.map_err(because(self.failure)),
            }
        });
    }

    fn offer_stash(self, obstacle: &str, env: &mut Env<'_>) {
        let text = format!(
            "{}\n\nThe changes can be set aside in a stash first. \
             They stay there until you pop it.",
            sentence(obstacle),
        );
        Question::new("Local changes are in the way", text)
            .then("Stash changes", move |env| {
                operation::start(self.title.clone(), env, move |cancel, _| {
                    self.stash_and_run(cancel)
                });
            })
            .ask(env);
    }

    /// Whatever comes of it, say where the changes of the user are.
    fn stash_and_run(&self, cancel: &Cancel) -> Result<Outcome, Notice> {
        match save_stash(&self.repository, None, cancel) {
            Ok(_) => {}
            Err(ChangeError::Cancelled) => return Ok(Outcome::default()),
            Err(error) => return Err(Notice::error(self.failure, &error)),
        }
        match (self.run)(&self.repository, cancel) {
            Ok(outcome) => Ok(Outcome {
                message: format!("{} {STASHED}", outcome.message),
                ..outcome
            }),
            Err(ChangeError::Cancelled) => Ok(Outcome::done(format!("Cancelled. {STASHED}"))),
            Err(error) => {
                let text = format!("{error}\n\n{STASHED}");
                Err(Notice::error(self.failure, &text))
            }
        }
    }
}

/// Whether a stash would take what is in the way.
fn can_be_stashed(error: &ChangeError) -> bool {
    match error {
        ChangeError::StagedChanges(_) => true,
        ChangeError::Collisions(Collisions { collisions, .. }) => {
            let mut changes = collisions.iter();
            // A stash leaves files that git does not track where they are.
            changes.all(|collision| collision.change != LocalChange::Untracked)
        }
        _ => false,
    }
}

/// Run a change that a form waits for.
pub(super) fn in_form(
    repository: &Repository,
    failure: &'static str,
    env: &Env<'_>,
    run: impl FnOnce(&Repository, &Cancel) -> ChangeResult<Outcome> + Send + 'static,
) -> Task<Outcome, Notice> {
    let repository = repository.clone();
    env.spawner
        .spawn_writing(move |cancel, _| run(&repository, cancel).map_err(because(failure)))
}

/// Add what went wrong in a hook to a message.
pub(super) fn with_hook(message: String, hook: HookOutcome) -> String {
    match hook.into_result() {
        Ok(()) => message,
        Err(failure) => format!("{message} {failure}"),
    }
}

#[cfg(test)]
mod tests;
