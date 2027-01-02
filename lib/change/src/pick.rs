use crate::{
    ChangeError, ChangeResult, Committed, Conflicts, Destination,
    commit::message_of,
    conflict::Stopped,
    head::tree_of,
    message::{self, Encoded, subject},
    place::{Addition, Log, Place},
    three_way::{Names, OURS, merge_trees},
    transition::check,
};
use bstr::BString;
use gitgrs_git::{CommitId, Repository, TreeId, find_commit};
use gitgrs_worker::Cancel;

#[derive(Clone, Debug)]
pub enum PickOutcome {
    /// The destination holds the change already, so that there is nothing to commit.
    Empty,
    Committed(Committed),
    Conflicts(Conflicts),
}

/// Make the change of a commit on another branch, as a new commit in the name of
/// the same author.
///
/// It fails with [`ChangeError::Collisions`] if it would overwrite local changes, and with
/// [`ChangeError::Uncommitted`] if it is prepared and a hook, say, refuses the commit.
/// After a cherry-pick with conflicts nothing has changed.
pub fn cherry_pick(
    repository: &Repository,
    commit: CommitId,
    destination: &Destination,
    cancel: &Cancel,
) -> ChangeResult<PickOutcome> {
    let local = repository.local();
    let (before, after) = change(&local, repository, commit)?;
    let text = message_of(&local, commit)?;
    let original = find_commit(&local, commit)?;
    let original = original.decode()?;
    let name = name(&local, commit, &text)?;
    let pick = Pick {
        base: before,
        theirs: after,
        names: [before_name(repository, commit, &name)?, name],
        addition: Addition {
            tree: after,
            operation: Stopped::CherryPick(commit),
            author: Some(repository.commit(commit)?.author),
            // The bytes stay as they are, whatever encoding is configured here.
            message: Encoded {
                bytes: original.message.to_owned(),
                encoding: original.encoding.map(BString::from),
            },
            log: Log::Subject {
                operation: "cherry-pick",
            },
        },
        text,
    };
    pick.run(repository, &local, destination, cancel)
}

/// Undo the change of a commit in a new one.
///
/// It fails with [`ChangeError::Collisions`] if it would overwrite local changes, and with
/// [`ChangeError::Uncommitted`] if it is prepared and a hook, say, refuses the commit.
/// After a revert with conflicts nothing has changed.
pub fn revert(
    repository: &Repository,
    commit: CommitId,
    destination: &Destination,
    cancel: &Cancel,
) -> ChangeResult<PickOutcome> {
    let local = repository.local();
    let (before, after) = change(&local, repository, commit)?;
    let reverted = message_of(&local, commit)?;
    let name = name(&local, commit, &reverted)?;
    let title = title_of_revert(subject(&reverted));
    let text = format!("{title}\n\nThis reverts commit {commit}.\n");
    let pick = Pick {
        base: after,
        theirs: before,
        names: [name.clone(), before_name(repository, commit, &name)?],
        addition: Addition {
            tree: before,
            operation: Stopped::Revert(commit),
            author: None,
            message: message::encode(&local, text.as_bytes())?,
            log: Log::Subject {
                operation: "revert",
            },
        },
        text,
    };
    pick.run(repository, &local, destination, cancel)
}

/// How markers call a commit.
fn name(local: &gix::Repository, commit: CommitId, message: &str) -> ChangeResult<String> {
    let id = local.find_commit(commit.object_id())?.id().shorten_or_id();
    Ok(format!("{id} ({})", subject(message)))
}

/// How markers call what was there before a commit with this name.
fn before_name(repository: &Repository, commit: CommitId, name: &str) -> ChangeResult<String> {
    let is_first = repository.commit(commit)?.parents.is_empty();
    Ok(if is_first {
        "(empty tree)".to_owned()
    } else {
        format!("parent of {name}")
    })
}

/// Reverting a revert brings the change back, which git calls a reapplication the
/// first time.
fn title_of_revert(reverted: &str) -> String {
    let inner = reverted
        .strip_prefix(r#"Revert ""#)
        .filter(|inner| !inner.starts_with(r#"Revert ""#));
    match inner {
        Some(inner) => format!(r#"Reapply "{inner}"#),
        None => format!(r#"Revert "{reverted}""#),
    }
}

/// The trees before and after a commit.
fn change(
    local: &gix::Repository,
    repository: &Repository,
    commit: CommitId,
) -> ChangeResult<(TreeId, TreeId)> {
    let parents = repository.commit(commit)?.parents;
    let before = match parents.as_slice() {
        [] => repository.empty_tree(),
        [parent] => tree_of(local, *parent)?,
        _ => return Err(ChangeError::MergeCommit(commit)),
    };
    Ok((before, tree_of(local, commit)?))
}

/// The change from one tree to another, on its way to a branch.
struct Pick {
    base: TreeId,
    theirs: TreeId,
    /// What the markers call the two trees.
    names: [String; 2],
    /// The commit to add, whose tree is yet to be found.
    addition: Addition,
    text: String,
}

impl Pick {
    fn run(
        self,
        repository: &Repository,
        local: &gix::Repository,
        destination: &Destination,
        cancel: &Cancel,
    ) -> ChangeResult<PickOutcome> {
        let place = Place::resolve(local, destination)?;
        let ours = tree_of(local, place.tip)?;
        let [base, theirs] = &self.names;
        let names = Names {
            base,
            ours: OURS,
            theirs,
        };
        let merged = merge_trees(local, self.base, ours, self.theirs, names)?;
        check(cancel)?;
        if !merged.is_clean {
            let conflicts =
                Conflicts::new(place, merged, self.addition.operation, self.text.into());
            return Ok(PickOutcome::Conflicts(conflicts));
        }
        if merged.tree == ours {
            return Ok(PickOutcome::Empty);
        }
        let addition = Addition {
            tree: merged.tree,
            ..self.addition
        };
        let committed = addition.commit(repository, local, &place, cancel)?;
        Ok(PickOutcome::Committed(committed))
    }
}

#[cfg(test)]
mod tests;
