use crate::{
    ChangeError, ChangeResult, Unfinished,
    content::Staged,
    head::Head,
    index::{LockedIndex, differences},
    transition::{FileTarget, LocalChanges, Step, Transition},
    unfinished::{self, SERIES},
};
use gitgrs_git::Repository;
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use std::collections::BTreeMap;

/// Give up a merge, a cherry-pick or a revert that waits for the user, along with
/// everything in the index and in files with conflicts.
///
/// Files that the operation did not touch keep their local changes. If one that it did
/// touch was edited and not staged, nothing changes, and the error is
/// [`ChangeError::Collisions`].
pub fn abort(repository: &Repository, cancel: &Cancel) -> ChangeResult<Unfinished> {
    let local = repository.local();
    let stopped = match unfinished::current(&local) {
        None | Some(Unfinished::Bisection) => return Err(ChangeError::NothingToAbort),
        Some(unfinished @ (Unfinished::Rebase | Unfinished::Patches)) => {
            return Err(ChangeError::Unfinished(unfinished));
        }
        Some(stopped) if local.git_dir().join(SERIES).exists() => {
            return Err(ChangeError::Series(stopped));
        }
        Some(stopped) => stopped,
    };
    let index = LockedIndex::acquire(&local)?;
    let tree = Head::read(&local)?.tree(&local)?;
    let steps: BTreeMap<_, _> = differences(&local, tree, index.state())?
        .into_iter()
        .map(|(path, committed)| {
            let step = Step {
                file: FileTarget::of(committed),
                staged: Some(Staged::of(committed)),
            };
            (path, step)
        })
        .collect();
    Transition::from(steps)
        .apply::<Host>(&local, index, LocalChanges::Protect, cancel)?
        .commit::<Host>()?;
    unfinished::clean_up(&local)?;
    Ok(stopped)
}

#[cfg(test)]
mod tests;
