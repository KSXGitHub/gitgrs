use super::{CommitDialog, Setting};
use crate::{
    commit::work::Change,
    env::{Effect, Env},
    notice::{Notice, sentence},
    operation::Outcome,
};
use gitgrs_change::{ChangeResult, HookOutcome, InitialMessage, Unfinished, initial_message};
use gitgrs_git::{CommitId, FileChange, GitResult, Repository, Role, Signature};
use gitgrs_worker::Cancel;
use std::sync::Arc;

/// What the dialog proposes to commit.
pub(super) struct Draft {
    pub(super) author: Signature,
    /// Whether the author and the date are those of an earlier commit.
    pub(super) is_dated: bool,
    pub(super) message: String,
    /// The commit to amend, if this is not about a new one.
    pub(super) amended: Option<CommitId>,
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
            amended: None,
            problem,
        }
    }
}

/// Propose to replace the last commit by one that says the same.
pub(super) fn amendment(repository: &Repository, cancel: &Cancel) -> ChangeResult<Draft> {
    let commit = repository.resolve("HEAD".into())?;
    let message = initial_message(repository, Some(commit), cancel)?;
    let author = repository.commit(commit)?.author;
    Ok(Draft {
        amended: Some(commit),
        ..Draft::new(message, author, true)
    })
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
        let (author, is_dated) = proposed_author(repository, unfinished, committer)?;
        let head = repository.resolve("HEAD".into()).ok();
        let message = initial_message(repository, None, cancel)?;
        let draft = Draft::new(message, author, is_dated);
        let setting = Setting {
            head,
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
