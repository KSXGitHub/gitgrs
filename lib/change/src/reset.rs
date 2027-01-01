use crate::{
    ChangeResult,
    content::{Content, Staged},
    head::{Head, tree_of},
    index::{LockedIndex, differences, refuse_unresolved},
    inspect::{FileState, Inspector},
    reflog,
    refs::{prepare, update},
    staging::replace_staged,
    transition::{FileTarget, LocalChanges, Step, Transition, check},
    unfinished::{self, ORIG_HEAD},
    worktree::{FsEdit, Worktree},
};
use gitgrs_git::{CommitId, RefName, RepoPath, Repository, TreeId};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use std::collections::BTreeMap;

/// What a reset changes besides the branch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResetMode {
    /// Nothing: what the branch had and the commit has not is staged.
    Soft,
    /// The index.
    Mixed,
    /// The index and the tracked files, whose local changes are lost. A file that
    /// `git update-index` marked as one to skip keeps its own.
    Hard,
}

/// Move the branch that is checked out, or a detached `HEAD`, to a commit.
///
/// [`ResetMode::Mixed`] and [`ResetMode::Hard`] give up a merge, a cherry-pick or a
/// revert that waits for the user. An untracked file that is in the way is
/// [`ChangeError::Collisions`](crate::ChangeError::Collisions) even for
/// [`ResetMode::Hard`], unless it is ignored. So is a local change to a file that
/// `git update-index` marked as one to skip or to assume unchanged, if the commit has
/// another version of it.
pub fn reset(
    repository: &Repository,
    to: CommitId,
    mode: ResetMode,
    cancel: &Cancel,
) -> ChangeResult<()> {
    reset_on::<Host>(repository, to, mode, cancel)
}

pub(crate) fn reset_on<Sys: FsEdit>(
    repository: &Repository,
    to: CommitId,
    mode: ResetMode,
    cancel: &Cancel,
) -> ChangeResult<()> {
    let local = repository.local();
    let tree = tree_of(&local, to)?;
    let mut index = LockedIndex::acquire(&local)?;
    let tip = Head::read(&local)?.commit();
    let from = tip.map(CommitId::object_id);
    let log = format!("reset: moving to {to}");
    let edit = update(RefName::new("HEAD")?, from, to.object_id(), log);
    let moved = prepare(&local, [edit])?;
    let author = reflog::author(repository)?;
    let move_tip = || {
        if let Some(tip) = tip {
            unfinished::write_id(&local, ORIG_HEAD, tip)?;
        }
        moved.commit(&author)
    };
    match mode {
        ResetMode::Soft => {
            unfinished::refuse(&local)?;
            refuse_unresolved(index.state())?;
            move_tip()?;
        }
        ResetMode::Mixed => {
            let changes = differences(&local, tree, index.state())?;
            let staged = changes
                .into_iter()
                .map(|(path, content)| (path, Staged::of(content)));
            replace_staged(&local, &mut index, staged.collect())?;
            check(cancel)?;
            index.commit_after::<Sys>(&local, move_tip)?;
        }
        ResetMode::Hard => {
            let steps = overwrite(&local, tree, &index, cancel)?;
            Transition::from(steps)
                .apply::<Sys>(&local, index, LocalChanges::Overwrite, cancel)?
                .commit_after::<Sys>(move_tip)?;
        }
    }
    match mode {
        ResetMode::Soft => Ok(()),
        ResetMode::Mixed | ResetMode::Hard => unfinished::clean_up(&local),
    }
}

/// The steps that make the index and the tracked files what the tree holds.
fn overwrite(
    local: &gix::Repository,
    tree: TreeId,
    index: &LockedIndex,
    cancel: &Cancel,
) -> ChangeResult<BTreeMap<RepoPath, Step>> {
    let step = |content| Step {
        file: FileTarget::of(content),
        staged: Some(Staged::of(content)),
    };
    let changes = differences(local, tree, index.state())?.into_iter();
    let mut steps: BTreeMap<_, _> = changes
        .map(|(path, content)| (path, step(content)))
        .collect();
    let worktree = Worktree::of(local)?;
    let mut inspector = Inspector::new(local, &worktree, index.state())?;
    for entry in index.state().entries() {
        check(cancel)?;
        let path = RepoPath::from(entry.path(index.state()));
        if steps.contains_key(&path) || inspector.is_left_out(&path, entry)? {
            continue;
        }
        let state = inspector.file_state(&path, entry, index.state())?;
        if !matches!(state, FileState::Unchanged(_)) {
            steps.insert(path, step(Some(Content::from(entry))));
        }
    }
    Ok(steps)
}

#[cfg(test)]
mod tests;
