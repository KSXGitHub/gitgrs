use super::{CommitDialog, Setting, basis::Basis};
use crate::{
    commit::work::Change,
    env::{Effect, Env},
    notice::Notice,
    operation::Outcome,
};
use gitgrs_change::{
    ChangeError, ChangeResult, HookOutcome, InitialMessage, Unfinished, initial_message,
};
use gitgrs_git::{GitResult, Repository, Role, Signature};
use gitgrs_worker::Cancel;

/// What the dialog proposes to commit.
pub(super) struct Draft {
    pub(super) author: Signature,
    /// Whether the author and the date are those of an earlier commit.
    pub(super) is_dated: bool,
    pub(super) message: String,
    /// What went wrong while the message was put together.
    pub(super) problem: Option<Notice>,
}

impl Draft {
    fn new(message: InitialMessage, author: Signature, is_dated: bool) -> Self {
        let hook = match message.hook {
            HookOutcome::Failed(failure) => Some(failure.to_string()),
            HookOutcome::Absent | HookOutcome::Passed { .. } => None,
        };
        let template = message
            .template_failure
            .map(|failure| format!("the template could not be read: {failure}"));
        let problems: Vec<String> = template.into_iter().chain(hook).collect();
        let problem = (!problems.is_empty())
            .then(|| Notice::error("The message may be incomplete", &problems.join("\n")));
        Self {
            author,
            is_dated,
            message: message.text,
            problem,
        }
    }
}

/// Propose to replace the last commit by one that says the same.
pub(super) fn amendment(repository: &Repository, cancel: &Cancel) -> ChangeResult<(Draft, Basis)> {
    let basis = Basis::read(repository, cancel)?;
    let commit = basis.head.ok_or(ChangeError::NoCommitYet)?;
    let message = initial_message(repository, Some(commit), cancel)?;
    let author = repository.commit(commit)?.author;
    Ok((Draft::new(message, author, true), basis))
}

/// Who a new commit is by, and whether that is the author of a commit that is picked.
fn proposed_author(
    repository: &Repository,
    unfinished: Option<Unfinished>,
    committer: Signature,
) -> GitResult<(Signature, bool)> {
    if unfinished == Some(Unfinished::CherryPick) {
        let picked = repository.resolve("CHERRY_PICK_HEAD".into())?;
        return Ok((repository.commit(picked)?.author, true));
    }
    let author = repository.signature(Role::Author)?.unwrap_or(committer);
    Ok((author, false))
}

/// Get everything ready that the dialog shows, and open it.
pub(in crate::commit) fn prepare(skips_hooks: bool) -> Change {
    let run = move |repository: &Repository, cancel: &Cancel| {
        let committer = match repository.signature(Role::Committer)? {
            Ok(committer) => committer,
            Err(missing) => {
                let notice = Notice::error("Failed to prepare the commit", &missing);
                return Ok(Outcome::then(move |env| env.report(notice)));
            }
        };
        let basis = Basis::read(repository, cancel)?;
        let (author, is_dated) = proposed_author(repository, basis.operation(), committer)?;
        let message = initial_message(repository, None, cancel)?;
        let draft = Draft::new(message, author, is_dated);
        let setting = Setting {
            signs: repository.config_flag("commit.gpgSign").unwrap_or_default(),
            repository: repository.clone(),
            basis,
            skips_hooks,
        };
        Ok(Outcome::then(move |env: &mut Env<'_>| {
            let dialog = CommitDialog::new(setting, draft, env);
            env.emit(Effect::Show(Box::new(dialog)));
        }))
    };
    Change::new("Preparing the commit", "Failed to prepare the commit", run).harmless()
}

#[cfg(test)]
mod tests;
