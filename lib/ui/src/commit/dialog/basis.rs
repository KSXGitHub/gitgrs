use crate::commit::strip::Waiting;
use gitgrs_change::{ChangeError, ChangeResult, Unfinished, staged_tree};
use gitgrs_git::{CommitId, FileChange, GitResult, Repository, TreeId};
use gitgrs_worker::Cancel;
use std::{borrow::Cow, sync::Arc};

/// What a commit is made from, as the dialog shows it. Another program can change it while
/// the message is written, and then there is no commit until the user has seen the change.
pub(super) struct Basis {
    /// The commit that is checked out, if there is one.
    pub(super) head: Option<CommitId>,
    /// What the index holds, unless it has conflicts.
    pub(super) tree: Option<TreeId>,
    pub(super) staged: Vec<Arc<FileChange>>,
    pub(super) waiting: Option<Waiting>,
}

impl Basis {
    pub(super) fn read(repository: &Repository, cancel: &Cancel) -> ChangeResult<Self> {
        let head = repository.resolve("HEAD".into()).ok();
        let tree = match staged_tree(repository) {
            Ok(tree) => Some(tree),
            Err(ChangeError::Unresolved(_)) => None,
            Err(error) => return Err(error),
        };
        let staged = match tree {
            Some(tree) => changes(repository, head, tree, cancel)?,
            None => repository.status(cancel)?.staged,
        };
        Ok(Self {
            head,
            tree,
            staged: staged.into_iter().map(Arc::new).collect(),
            waiting: Waiting::read(repository),
        })
    }

    /// Why there can be no commit.
    pub(super) fn obstacle(&self, amends: bool) -> Option<Cow<'static, str>> {
        // A merge is worth a commit even if it changes no file.
        let is_empty = self.staged.is_empty() && self.operation() != Some(Unfinished::Merge);
        if self.tree.is_none() {
            Some("Some files still have conflicts. Resolve them and stage the files first.".into())
        } else if !is_empty || amends {
            None
        } else if let Some(advice) = self.waiting.and_then(advice_on_nothing) {
            Some(advice)
        } else if self.can_amend() {
            Some("Nothing is staged. Amend the previous commit to change only its message.".into())
        } else {
            Some("Nothing is staged. Stage some changes first.".into())
        }
    }

    pub(super) fn operation(&self) -> Option<Unfinished> {
        self.waiting.map(|waiting| waiting.operation)
    }

    pub(super) fn can_amend(&self) -> bool {
        let is_refused = matches!(
            self.operation(),
            Some(Unfinished::Merge | Unfinished::CherryPick),
        );
        self.head.is_some() && !is_refused
    }
}

/// What to do about an operation that the user resolved to no change, which git does not
/// commit either.
fn advice_on_nothing(waiting: Waiting) -> Option<Cow<'static, str>> {
    let abort = match waiting.operation {
        Unfinished::CherryPick => {
            "Nothing is staged. Stage some changes, or abort the cherry-pick."
        }
        Unfinished::Revert => "Nothing is staged. Stage some changes, or abort the revert.",
        _ => return None,
    };
    Some(match waiting.skip {
        Some(skip) => format!("Nothing is staged. Stage some changes, or run {skip}.").into(),
        None => abort.into(),
    })
}

/// What a tree changes about a commit. A file that was renamed is there under both names, as
/// in the list of staged files.
fn changes(
    repository: &Repository,
    head: Option<CommitId>,
    tree: TreeId,
    cancel: &Cancel,
) -> GitResult<Vec<FileChange>> {
    let old = match head {
        Some(commit) => repository.tree_of(commit)?,
        None => repository.empty_tree(),
    };
    let changes = repository.tree_changes(old, tree, cancel)?;
    Ok(changes.into_iter().flat_map(split_rename).collect())
}

fn split_rename(change: FileChange) -> impl Iterator<Item = FileChange> {
    let is_renamed = change.renamed_from().is_some();
    let (removal, rest) = if is_renamed || change.is_copy {
        let removal = FileChange {
            old: change.old,
            ..FileChange::default()
        };
        let addition = FileChange {
            new: change.new,
            ..FileChange::default()
        };
        ((!change.is_copy).then_some(removal), addition)
    } else {
        (None, change)
    };
    removal.into_iter().chain([rest])
}

#[cfg(test)]
mod tests;
