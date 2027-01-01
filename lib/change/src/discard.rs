use crate::{
    ChangeError, ChangeResult,
    content::{Content, Staged},
    index::{LockedIndex, entries_below, snapshot, staged_entry},
    transition::{FileTarget, LocalChanges, Step, Transition, check},
    worktree::{FsEdit, Occupant, Worktree},
};
use gitgrs_git::{RepoPath, Repository};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use gix::{
    AttributeStack,
    index::{
        State,
        entry::{Flags, Mode},
    },
    worktree::stack::state::ignore::Source,
};
use std::collections::BTreeMap;

/// Overwrite each file with what the index holds, which gives up its unstaged
/// changes.
///
/// An untracked file that is in the way is not lost:
/// [`ChangeError::Collisions`] names it.
pub fn discard(repository: &Repository, paths: &[RepoPath], cancel: &Cancel) -> ChangeResult<()> {
    discard_on::<Host>(repository, paths, cancel)
}

pub(crate) fn discard_on<Sys: FsEdit>(
    repository: &Repository,
    paths: &[RepoPath],
    cancel: &Cancel,
) -> ChangeResult<()> {
    let local = repository.local();
    let index = LockedIndex::acquire(&local)?;
    let steps: BTreeMap<RepoPath, Step> = paths
        .iter()
        .map(|path| Ok((path.clone(), restoration(index.state(), path)?)))
        .collect::<ChangeResult<_>>()?;
    Transition::from(steps)
        .apply::<Sys>(&local, index, LocalChanges::Overwrite, cancel)?
        .commit::<Sys>()
}

fn restoration(index: &State, path: &RepoPath) -> ChangeResult<Step> {
    let content =
        staged_content(index, path)?.ok_or_else(|| ChangeError::NothingStaged(path.clone()))?;
    Ok(Step {
        file: FileTarget::Content(content),
        // The same as before, which gives the entry the stat data of the new file.
        staged: Some(Staged::Content(content)),
    })
}

/// The file that the index holds at a path.
pub(crate) fn staged_content(index: &State, path: &RepoPath) -> ChangeResult<Option<Content>> {
    let Some(entry) = staged_entry(index, path.as_bstr()) else {
        return match index.entry_range(path.as_bstr()) {
            Some(_) => Err(ChangeError::Unresolved(vec![path.clone()])),
            None => Ok(None),
        };
    };
    if entry.mode == Mode::COMMIT {
        return Err(ChangeError::Submodule(path.clone()));
    }
    let is_announced = entry.flags.contains(Flags::INTENT_TO_ADD);
    Ok((!is_announced).then(|| entry.into()))
}

/// Delete files that git does not track.
///
/// Of a directory, this deletes what `git clean -d` does: ignored files and other
/// repositories stay.
pub fn delete_untracked(
    repository: &Repository,
    paths: &[RepoPath],
    cancel: &Cancel,
) -> ChangeResult<()> {
    let local = repository.local();
    let index = snapshot(&local)?;
    let worktree = Worktree::of(&local)?;
    for path in paths {
        worktree.check_name(path, Mode::FILE)?;
        let is_tracked =
            index.entry_range(path.as_bstr()).is_some() || !entries_below(&index, path).is_empty();
        if is_tracked {
            return Err(ChangeError::Tracked(path.clone()));
        }
        if worktree.is_repository(path)? {
            return Err(ChangeError::NestedRepository(path.clone()));
        }
    }
    let source = Source::WorktreeThenIdMappingIfNotSkipped;
    let mut sweeper = Sweeper {
        ignored: local.excludes(&index, None, source)?,
        worktree,
        cancel,
    };
    for path in paths {
        check(cancel)?;
        match sweeper.worktree.occupant(path)? {
            Occupant::Directory => sweeper.sweep(path)?,
            _ => sweeper.worktree.remove::<Host>(path)?,
        }
    }
    Ok(())
}

struct Sweeper<'run> {
    worktree: Worktree,
    ignored: AttributeStack<'run>,
    cancel: &'run Cancel,
}

impl Sweeper<'_> {
    fn sweep(&mut self, directory: &RepoPath) -> ChangeResult<()> {
        for path in self.worktree.children(directory)? {
            check(self.cancel)?;
            let is_directory = matches!(self.worktree.occupant(&path)?, Occupant::Directory);
            let mode = if is_directory { Mode::DIR } else { Mode::FILE };
            let is_ignored = self
                .ignored
                .at_entry(path.as_bstr(), Some(mode))?
                .is_excluded();
            if is_ignored || self.worktree.is_repository(&path)? {
                continue;
            }
            if is_directory {
                self.sweep(&path)?;
            } else {
                self.worktree.remove::<Host>(&path)?;
            }
        }
        self.worktree.prune::<Host>(directory);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
