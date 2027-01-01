//! Taking the working directory and the index from one tree to another.
//!
//! Every operation that writes files goes through here, in three stages. A
//! [`Transition`] says what has to hold at each path, [`plan`] compares that with
//! what the user has and refuses to lose any of it, and [`apply`] does the work.

pub(crate) use apply::Applied;

mod apply;
mod journal;
mod plan;

use crate::{
    ChangeError, ChangeResult,
    content::{Content, Staged},
    error::{Collision, Collisions, LocalChange},
    index::{LockedIndex, staged_entry},
    three_way::Merged,
    tree::TreeReader,
    worktree::FsEdit,
};
use gitgrs_git::{RepoPath, TreeId};
use gitgrs_worker::Cancel;
use gix::{
    diff::{Options, tree_with_rewrites::Change},
    objs::tree::EntryMode,
};
use std::collections::BTreeMap;

/// What the working directory has to hold at a path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FileTarget {
    /// Whatever it holds now.
    Keep,
    /// A file that the index does not know is in the way, as it is for git.
    Nothing,
    Content(Content),
}

impl FileTarget {
    pub(crate) fn of(content: Option<Content>) -> Self {
        match content {
            Some(content) => Self::Content(content),
            None => Self::Nothing,
        }
    }
}

/// What becomes of one path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Step {
    pub(crate) file: FileTarget,
    /// Nothing where the index keeps its entry.
    pub(crate) staged: Option<Staged>,
}

/// What becomes of a file that differs from the index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LocalChanges {
    Protect,
    /// As [`Self::Protect`], for an index that holds the local changes in memory alone. The
    /// files themselves are kept until the transition is done.
    SetAside,
    /// The user asked for the tracked files to be replaced. Untracked ones are
    /// protected all the same, and so are those that the user marked with
    /// `git update-index`, unless the index has the version to write.
    Overwrite,
}

/// A change of the working directory and the index, path by path.
#[derive(Debug, Default)]
pub(crate) struct Transition {
    steps: BTreeMap<RepoPath, Step>,
    /// The paths whose entries in the index are neither what the operation starts
    /// from nor what it ends with.
    collisions: Vec<Collision>,
}

impl From<BTreeMap<RepoPath, Step>> for Transition {
    fn from(steps: BTreeMap<RepoPath, Step>) -> Self {
        Self {
            steps,
            collisions: Vec::new(),
        }
    }
}

/// What two trees hold at a path where they differ.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct TreeChange {
    pub(crate) old: Option<Content>,
    pub(crate) new: Option<Content>,
}

/// The files that differ between two trees, without looking for renames.
pub(crate) fn tree_changes(
    repository: &gix::Repository,
    old: TreeId,
    new: TreeId,
) -> ChangeResult<BTreeMap<RepoPath, TreeChange>> {
    if old == new {
        return Ok(BTreeMap::new());
    }
    let old = repository.find_tree(old.object_id())?;
    let new = repository.find_tree(new.object_id())?;
    let content = |mode: EntryMode, id| (!mode.is_tree()).then(|| Content::of_tree_entry(mode, id));
    let mut changes: BTreeMap<RepoPath, TreeChange> = BTreeMap::new();
    for change in repository.diff_tree_to_tree(&old, &new, Options::default())? {
        let (path, old, new) = match change {
            Change::Addition {
                location,
                entry_mode,
                id,
                ..
            } => (location, None, content(entry_mode, id)),
            Change::Deletion {
                location,
                entry_mode,
                id,
                ..
            } => (location, content(entry_mode, id), None),
            Change::Modification {
                location,
                previous_entry_mode,
                previous_id,
                entry_mode,
                id,
            } => (
                location,
                content(previous_entry_mode, previous_id),
                content(entry_mode, id),
            ),
            // They are not asked for.
            Change::Rewrite { .. } => continue,
        };
        if old.is_none() && new.is_none() {
            continue;
        }
        let entry = changes.entry(path.into()).or_default();
        entry.old = entry.old.or(old);
        entry.new = entry.new.or(new);
    }
    Ok(changes)
}

impl Transition {
    /// The steps that take the user from `old`, which the index was read from,
    /// to `new`, and keep what the user staged meanwhile at other paths.
    pub(crate) fn between_trees(
        repository: &gix::Repository,
        old: TreeId,
        new: TreeId,
        index: &LockedIndex,
    ) -> ChangeResult<Self> {
        // Without an index file, nothing was ever checked out.
        let old = if index.is_born() {
            old
        } else {
            repository.empty_tree().id.into()
        };
        let mut transition = Self::default();
        for (path, change) in tree_changes(repository, old, new)? {
            transition.add(path, change, index);
        }
        Ok(transition)
    }

    /// The steps from `old` to the outcome of a merge, conflicts included.
    pub(crate) fn to_merged(
        repository: &gix::Repository,
        old: TreeId,
        merged: &Merged,
        index: &LockedIndex,
    ) -> ChangeResult<Self> {
        let mut transition = Self::between_trees(repository, old, merged.tree, index)?;
        let mut files = TreeReader::new(repository, merged.tree);
        for (path, sides) in &merged.conflicts {
            let step = Step {
                file: FileTarget::of(files.file(path)?),
                staged: Some(Staged::Conflict(*sides)),
            };
            transition.steps.insert(path.clone(), step);
        }
        Ok(transition)
    }

    /// Add steps for paths that have none yet.
    pub(crate) fn extend(&mut self, steps: impl IntoIterator<Item = (RepoPath, Step)>) {
        self.steps.extend(steps);
    }

    fn add(&mut self, path: RepoPath, change: TreeChange, index: &LockedIndex) {
        let staged = staged_entry(index.state(), path.as_bstr()).map(Content::from);
        let is_settled = staged == change.new;
        if !is_settled && staged != change.old {
            self.collisions.push(Collision {
                path,
                change: LocalChange::Staged,
            });
            return;
        }
        let step = Step {
            file: if is_settled && staged.is_some() {
                FileTarget::Keep
            } else {
                FileTarget::of(change.new)
            },
            staged: (!is_settled).then(|| Staged::of(change.new)),
        };
        self.steps.insert(path, step);
    }

    /// Change the files and `index`, or nothing at all but for directories that held
    /// no file, which can be gone. The index file itself is only replaced when the
    /// caller commits [`Applied`].
    pub(crate) fn apply<'repo, Sys: FsEdit>(
        self,
        repository: &'repo gix::Repository,
        index: LockedIndex,
        local_changes: LocalChanges,
        cancel: &Cancel,
    ) -> ChangeResult<Applied<'repo>> {
        let plan = plan::make_plan(repository, self, index.state(), local_changes, cancel)?;
        apply::execute::<Sys>(repository, plan, index, cancel)
    }
}

pub(crate) fn refuse_collisions(mut collisions: Vec<Collision>) -> ChangeResult<()> {
    if collisions.is_empty() {
        return Ok(());
    }
    collisions.sort();
    collisions.dedup();
    Err(ChangeError::Collisions(Collisions { collisions }))
}

pub(crate) fn check(cancel: &Cancel) -> ChangeResult<()> {
    if cancel.is_cancelled() {
        return Err(ChangeError::Cancelled);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
