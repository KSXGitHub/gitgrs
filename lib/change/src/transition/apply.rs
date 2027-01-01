//! Carrying out a plan, and taking it back when a step fails.

use super::{
    check,
    journal::{Journal, Undo},
    plan::{Action, Before, Plan},
};
use crate::{
    ChangeError, ChangeResult,
    content::{Content, Staged},
    filters::{Filters, blob_bytes},
    index::LockedIndex,
    worktree::{Occupant, Worktree},
};
use gitgrs_git::RepoPath;
use gitgrs_worker::Cancel;
use gix::index::{entry::Stat, fs::Metadata};

/// A transition that is done but for the index file.
pub(crate) struct Applied<'repo> {
    repository: &'repo gix::Repository,
    worktree: Worktree,
    journal: Journal<'repo>,
    index: LockedIndex,
}

pub(super) fn execute<'repo>(
    repository: &'repo gix::Repository,
    plan: Plan,
    mut index: LockedIndex,
    cancel: &Cancel,
) -> ChangeResult<Applied<'repo>> {
    let worktree = Worktree::of(repository)?;
    let journal = Journal::new(repository, worktree.clone(), index.state().clone());
    index.stage(&plan.staged);
    for path in &plan.skipped {
        index.skip_worktree(path);
    }
    let mut applied = Applied {
        repository,
        worktree,
        journal,
        index,
    };
    match applied.run(&plan, cancel) {
        Ok(()) => Ok(applied),
        Err(cause) => Err(applied.roll_back(cause)),
    }
}

impl Applied<'_> {
    fn run(&mut self, plan: &Plan, cancel: &Cancel) -> ChangeResult<()> {
        // The directories have to be free of their old files before a new file
        // can take the place of one.
        for action in &plan.actions {
            check(cancel)?;
            if action.after.is_none() {
                self.confirm(action)?;
                self.remove(action)?;
            }
        }
        for path in &plan.evicted {
            self.evict(path)?;
        }
        let repository = self.repository;
        let mut filters = Filters::of_index(repository, self.index.state())?;
        for action in &plan.actions {
            check(cancel)?;
            if let Some(content) = action.after {
                self.confirm(action)?;
                let metadata = self.write(&mut filters, action, content)?;
                self.record(&action.path, content, plan, metadata.as_ref());
            }
        }
        Ok(())
    }

    /// Check that the user did not change the path since the plan was made.
    fn confirm(&self, action: &Action) -> ChangeResult<()> {
        let is_as_planned = match (action.before, self.worktree.occupant(&action.path)?) {
            (Before::Whatever, _) | (_, Occupant::Directory) => true,
            (Before::Unchanged { content, .. }, Occupant::Nothing) if content.is_submodule() => {
                true
            }
            (Before::Nothing, occupant) => !matches!(occupant, Occupant::Entry(_)),
            (Before::Unchanged { stat, .. }, Occupant::Entry(metadata)) => {
                Stat::from_fs(&metadata).is_ok_and(|now| now == stat)
            }
            (Before::Unchanged { .. }, _) => false,
        };
        if is_as_planned {
            Ok(())
        } else {
            Err(ChangeError::ContentMoved(action.path.clone()))
        }
    }

    fn remove(&mut self, action: &Action) -> ChangeResult<()> {
        let path = &action.path;
        match action.before {
            Before::Nothing => self.worktree.remove(path)?,
            Before::Whatever => self.evict(path)?,
            Before::Unchanged { content, .. } if content.is_submodule() => {
                self.worktree.remove_submodule(path)?;
                self.journal.push(path, Undo::CreateDirectory);
            }
            Before::Unchanged { content, .. } => {
                self.worktree.remove(path)?;
                self.journal.push(path, Undo::Restore(content));
            }
        }
        Ok(())
    }

    /// Take a file away whose content may exist nowhere else.
    fn evict(&mut self, path: &RepoPath) -> ChangeResult<()> {
        if let Some(aside) = self.worktree.take_out(path)? {
            self.journal.push(path, Undo::PutBack(aside));
        }
        Ok(())
    }

    fn write(
        &mut self,
        filters: &mut Filters<'_>,
        action: &Action,
        content: Content,
    ) -> ChangeResult<Option<Metadata>> {
        let path = &action.path;
        if content.is_submodule() {
            self.create_submodule(action)?;
            return Ok(None);
        }
        let undo = self.make_way(action)?;
        let blob = blob_bytes(self.repository, content)?;
        let mut smudged = filters.smudge(path, content, &blob)?;
        let metadata = self.worktree.write(path, content.mode, &mut smudged)?;
        self.journal.push(path, undo);
        Ok(Some(metadata))
    }

    /// Prepare a path for a new file, and return what undoes writing it. An old file whose
    /// content the index names stays, and is replaced in one step.
    fn make_way(&mut self, action: &Action) -> ChangeResult<Undo> {
        let path = &action.path;
        match (action.before, self.worktree.occupant(path)?) {
            (_, Occupant::Directory) => {
                self.worktree.remove_hollow_directory(path)?;
                self.journal.push(path, Undo::CreateDirectory);
            }
            (Before::Whatever, Occupant::Entry(_)) => {
                let aside = self.worktree.set_aside(path)?;
                self.journal.push(path, Undo::PutBack(aside));
            }
            (Before::Unchanged { content, .. }, Occupant::Entry(_)) => {
                return Ok(Undo::Restore(content));
            }
            _ => {}
        }
        Ok(Undo::Remove)
    }

    fn create_submodule(&mut self, action: &Action) -> ChangeResult<()> {
        let path = &action.path;
        if let Occupant::Directory = self.worktree.occupant(path)? {
            return Ok(());
        }
        self.remove(action)?;
        self.worktree.create_directory(path)?;
        self.journal.push(path, Undo::Remove);
        Ok(())
    }

    fn record(
        &mut self,
        path: &RepoPath,
        content: Content,
        plan: &Plan,
        metadata: Option<&Metadata>,
    ) {
        let Some(metadata) = metadata else { return };
        if plan.staged.get(path) == Some(&Staged::Content(content)) {
            let stat = Stat::from_fs(metadata).unwrap_or_default();
            self.index.record_stat(path, stat);
        } else {
            self.index.distrust_stat(path);
        }
    }

    pub(crate) fn index_mut(&mut self) -> &mut LockedIndex {
        &mut self.index
    }

    /// Replace the index file.
    pub(crate) fn commit(self) -> ChangeResult<()> {
        match self.index.commit(self.repository) {
            Ok(()) => {
                self.journal.close();
                Ok(())
            }
            Err(cause) => Err(self.journal.take_back(cause)),
        }
    }

    /// Put the files back after `cause`, and leave the index file alone.
    pub(crate) fn roll_back(self, cause: ChangeError) -> ChangeError {
        self.journal.take_back(cause)
    }
}

#[cfg(test)]
mod tests;
