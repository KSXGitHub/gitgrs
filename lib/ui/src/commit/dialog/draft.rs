use super::{CommitDialog, Setting};
use crate::{
    commit::work::Change,
    env::{Effect, Env},
    notice::{Notice, sentence},
    operation::Outcome,
};
use gitgrs_change::{ChangeResult, HookOutcome, InitialMessage, Unfinished, initial_message};
use gitgrs_git::{FileChange, GitResult, Repository, Role, Signature};
use gitgrs_worker::Cancel;
use std::sync::Arc;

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
        let problem = match message.hook {
            HookOutcome::Failed(failure) => {
                Some(Notice::error("The message may be incomplete", &failure))
            }
            HookOutcome::Absent | HookOutcome::Passed { .. } => None,
        };
        Self {
            author,
            is_dated,
            message: message.text,
            problem,
        }
    }
}

/// The author of the commit that a revision names.
fn author_of(repository: &Repository, revision: &str) -> GitResult<Signature> {
    let commit = repository.resolve(revision.into())?;
    Ok(repository.commit(commit)?.author)
}

/// Propose to replace the last commit by one that says the same.
pub(super) fn amendment(repository: &Repository, cancel: &Cancel) -> ChangeResult<Draft> {
    let message = initial_message(repository, true, cancel)?;
    let author = author_of(repository, "HEAD")?;
    Ok(Draft::new(message, author, true))
}

/// Get everything ready that the dialog shows, and open it.
pub(in crate::commit) fn prepare(
    staged: Vec<Arc<FileChange>>,
    unfinished: Option<Unfinished>,
    has_conflicts: bool,
    skips_hooks: bool,
) -> Change {
    let run = move |repository: &Repository, cancel: &Cancel| {
        let committer = match repository.signature(Role::Committer)? {
            Ok(committer) => committer,
            Err(missing) => {
                let text = format!(
                    "{}. Set `user.name` and `user.email` in the configuration of git.",
                    sentence(&missing.to_string()),
                );
                let notice = Notice::error("Missing author details", &text);
                return Ok(Outcome::then(move |env| env.report(notice)));
            }
        };
        let picked = match unfinished {
            Some(Unfinished::CherryPick) => Some(author_of(repository, "CHERRY_PICK_HEAD")?),
            _ => None,
        };
        let is_dated = picked.is_some();
        let author = match picked {
            Some(author) => author,
            None => repository.signature(Role::Author)?.unwrap_or(committer),
        };
        let message = initial_message(repository, false, cancel)?;
        let draft = Draft::new(message, author, is_dated);
        let setting = Setting {
            has_commit: repository.resolve("HEAD".into()).is_ok(),
            signs: repository.config_flag("commit.gpgSign").unwrap_or_default(),
            repository: repository.clone(),
            staged,
            unfinished,
            has_conflicts,
            skips_hooks,
        };
        Ok(Outcome::then(move |env: &mut Env<'_>| {
            let dialog = CommitDialog::new(setting, draft, env);
            env.emit(Effect::Show(Box::new(dialog)));
        }))
    };
    Change::new("Preparing the commit", "Failed to prepare the commit", run).harmless()
}
