//! Pushing, and what follows from it.

use super::{because, branch, hooks::Hooks};
use crate::{
    dialog::{FormDialog, Question},
    env::{Effect, Env},
    notice::Notice,
    operation::{self, Outcome},
    output::OutputDialog,
    repository::Opened,
};
use attempts::{is_pushed, messages_of, problem_of, urls_of};
use form::PushForm;
use gitgrs_change::follow_remote_ref;
use gitgrs_git::{BranchName, RefName, RemoteName, RemoteRef, Repository, UnknownOrigin};
use gitgrs_remote::{PushOptions, PushSource, PushSpec, RemoteError, Session};
use gitgrs_worker::{Cancel, Progress};
use std::sync::Arc;

mod attempts;
mod form;

/// What to push, and where to.
#[derive(Clone, Debug)]
struct Plan {
    repository: Repository,
    remote: RemoteName,
    spec: PushSpec,
    /// The branch that is to follow the pushed one.
    follower: Option<BranchName>,
}

pub(super) fn push(opened: &Arc<Opened>, source: PushSource, env: &mut Env<'_>) {
    FormDialog::open(PushForm::new(Arc::clone(opened), source), env);
}

pub(super) fn delete_remote_branch(opened: &Opened, name: &RefName, env: &mut Env<'_>) {
    let RemoteRef { remote, name } = match opened.snapshot.tracking.origin(name) {
        Ok(origin) => origin,
        Err(UnknownOrigin::Untracked(name)) => return branch::delete(opened, &name, env),
        Err(unknown) => {
            let title = format!("Failed to delete “{}”", name.short());
            return env.report(Notice::error(title, &unknown));
        }
    };
    let text = format!(
        "The branch “{}” will be deleted from {remote}, for everybody who uses it.",
        name.short(),
    );
    let plan = Plan {
        repository: opened.repository.clone(),
        remote,
        spec: PushSpec {
            source: None,
            destination: name,
            force: false,
            expected: None,
        },
        follower: None,
    };
    Question::new("Confirm remote branch deletion", text)
        .then("Delete", move |env| plan.start(env))
        .destructive()
        .ask(env);
}

impl Plan {
    /// Push, after asking once more if commits can be lost.
    fn confirm(self, env: &mut Env<'_>) {
        if !self.spec.force {
            return self.start(env);
        }
        let text = format!(
            "“{}” will be replaced on {}. Commits that are only there will be lost.",
            self.spec.destination.short(),
            self.remote,
        );
        Question::new("Confirm forced push", text)
            .then("Force push", move |env| self.start(env))
            .destructive()
            .ask(env);
    }

    fn start(self, env: &mut Env<'_>) {
        let title = format!("Pushing to {}", self.remote);
        let session = Session::new(env.credentials.clone());
        operation::start(title, env, move |cancel, progress| {
            self.run(session, cancel, progress)
        });
    }

    fn run(
        &self,
        session: Session,
        cancel: &Cancel,
        progress: &Progress,
    ) -> Result<Outcome, Notice> {
        let session = Session {
            cancel: cancel.clone(),
            progress: progress.clone(),
            ..session
        };
        let options = PushOptions {
            atomic: false,
            hooks: Some(Arc::new(Hooks {
                repository: self.repository.clone(),
                cancel: cancel.clone(),
            })),
        };
        let failure = format!("Failed to push to {}", self.remote);
        let specs = [self.spec.clone()];
        let attempts =
            gitgrs_remote::push(&self.repository, &self.remote, &specs, &options, &session);
        let attempts = match attempts {
            Ok(attempts) => attempts,
            Err(RemoteError::Cancelled) => return Ok(Outcome::default()),
            Err(error) => return Err(Notice::error(failure, &error)),
        };
        let messages = messages_of(&attempts);
        let followed = if is_pushed(&attempts) {
            self.follow()
        } else {
            Ok(())
        };
        if let Some(problem) = problem_of(&attempts) {
            let problem = match followed {
                Ok(()) => problem,
                Err(notice) => format!("{problem}\n{notice}"),
            };
            let notice = Notice::error(failure, &problem);
            let said = server_output(notice.title.clone(), notice.text.clone(), &messages);
            return said.map(Outcome::then).ok_or(notice);
        }
        followed?;
        let said = server_output("Push output".to_owned(), String::new(), &messages);
        Ok(Outcome {
            message: format!("Pushed to {}.", urls_of(&attempts)),
            sequel: said.map(|show| -> operation::Sequel { Box::new(show) }),
            ..Outcome::default()
        })
    }

    fn follow(&self) -> Result<(), Notice> {
        let Some(branch) = &self.follower else {
            return Ok(());
        };
        let failure = "The branch is pushed, but its upstream could not be set";
        let pushed = RemoteRef {
            remote: self.remote.clone(),
            name: self.spec.destination.clone(),
        };
        let repository = self.repository.reopen().map_err(because(failure))?;
        follow_remote_ref(&repository, branch, &pushed).map_err(because(failure))
    }
}

/// Show what the server said, if it said something.
fn server_output(
    title: String,
    label: String,
    messages: &str,
) -> Option<impl FnOnce(&mut Env<'_>) + Send + use<>> {
    let output = OutputDialog::new(title, label, messages);
    let output = Some(output).filter(|output| !output.is_blank())?;
    Some(|env: &mut Env<'_>| env.emit(Effect::Show(Box::new(output))))
}
