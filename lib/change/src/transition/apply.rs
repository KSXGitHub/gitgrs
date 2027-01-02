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
    worktree::{FsEdit, Occupant, Worktree},
};
use gitgrs_git::RepoPath;
use gitgrs_host::{FsCreateDir, FsOpen, FsRemoveDir, FsRemoveFile, FsRename};
use gitgrs_worker::Cancel;
use gix::index::{entry::Stat, fs::Metadata};

/// A transition that is done but for the index file.
pub(crate) struct Applied<'repo> {
    repository: &'repo gix::Repository,
    worktree: Worktree,
    journal: Journal<'repo>,
    index: LockedIndex,
}

pub(super) fn execute<'repo, Sys: FsEdit>(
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
    match applied.run::<Sys>(&plan, cancel) {
        Ok(()) => Ok(applied),
        Err(cause) => Err(applied.roll_back::<Sys>(cause)),
    }
}

impl Applied<'_> {
    fn run<Sys: FsEdit>(&mut self, plan: &Plan, cancel: &Cancel) -> ChangeResult<()> {
        // The directories have to be free of their old files before a new file
        // can take the place of one.
        for action in &plan.actions {
            check(cancel)?;
            if action.after.is_none() {
                self.confirm(action)?;
                self.remove::<Sys>(action)?;
            }
        }
        for path in &plan.evicted {
            self.evict::<Sys>(path)?;
        }
        let repository = self.repository;
        let mut filters = Filters::of_index(repository, self.index.state())?;
        for action in &plan.actions {
            check(cancel)?;
            if let Some(content) = action.after {
                self.confirm(action)?;
                let metadata = self.write::<Sys>(&mut filters, action, content)?;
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
            (
                Before::Unchanged { stat, .. } | Before::Captured { stat },
                Occupant::Entry(metadata),
            ) => Stat::from_fs(&metadata).is_ok_and(|now| now == stat),
            (Before::Unchanged { .. } | Before::Captured { .. }, _) => false,
        };
        if is_as_planned {
            Ok(())
        } else {
            Err(ChangeError::ContentMoved(action.path.clone()))
        }
    }

    fn remove<Sys>(&mut self, action: &Action) -> ChangeResult<()>
    where
        Sys: FsOpen + FsRemoveDir + FsRemoveFile + FsRename,
    {
        let path = &action.path;
        match action.before {
            Before::Nothing => self.worktree.remove::<Sys>(path)?,
            Before::Captured { .. } | Before::Whatever => self.evict::<Sys>(path)?,
            Before::Unchanged { content, .. } if content.is_submodule() => {
                self.worktree.remove_submodule::<Sys>(path)?;
                self.journal.push(path, Undo::CreateDirectory);
            }
            Before::Unchanged { content, .. } => {
                self.worktree.remove::<Sys>(path)?;
                self.journal.push(path, Undo::Restore(content));
            }
        }
        Ok(())
    }

    /// Take a file away whose content may exist nowhere else.
    fn evict<Sys>(&mut self, path: &RepoPath) -> ChangeResult<()>
    where
        Sys: FsOpen + FsRemoveDir + FsRemoveFile + FsRename,
    {
        if let Some(aside) = self.worktree.take_out::<Sys>(path)? {
            self.journal.push(path, Undo::PutBack(aside));
        }
        Ok(())
    }

    fn write<Sys: FsEdit>(
        &mut self,
        filters: &mut Filters<'_>,
        action: &Action,
        content: Content,
    ) -> ChangeResult<Option<Metadata>> {
        let path = &action.path;
        if content.is_submodule() {
            self.create_submodule::<Sys>(action)?;
            return Ok(None);
        }
        let undo = self.make_way::<Sys>(action)?;
        let blob = blob_bytes(self.repository, content)?;
        let mut smudged = filters.smudge(path, content, &blob)?;
        let metadata = self
            .worktree
            .write::<Sys>(path, content.mode, &mut smudged)?;
        if let Some(undo) = undo {
            self.journal.push(path, undo);
        }
        Ok(Some(metadata))
    }

    /// Prepare a path for a new file, and return what undoes writing it, unless an undo of
    /// the preparation does. An old file whose content the index names stays, and is replaced
    /// in one step.
    fn make_way<Sys>(&mut self, action: &Action) -> ChangeResult<Option<Undo>>
    where
        Sys: FsOpen + FsRemoveDir + FsRemoveFile + FsRename,
    {
        let path = &action.path;
        match (action.before, self.worktree.occupant(path)?) {
            (_, Occupant::Directory) => {
                self.worktree.remove_hollow_directory::<Sys>(path)?;
                self.journal.push(path, Undo::CreateDirectory);
            }
            (Before::Captured { .. } | Before::Whatever, Occupant::Entry(_)) => {
                let aside = self.worktree.set_aside::<Sys>(path)?;
                self.journal.push(path, Undo::PutBack(aside));
                return Ok(None);
            }
            (Before::Unchanged { content, .. }, Occupant::Entry(_)) => {
                return Ok(Some(Undo::Restore(content)));
            }
            _ => {}
        }
        Ok(Some(Undo::Remove))
    }

    fn create_submodule<Sys>(&mut self, action: &Action) -> ChangeResult<()>
    where
        Sys: FsCreateDir + FsOpen + FsRemoveDir + FsRemoveFile + FsRename,
    {
        let path = &action.path;
        if let Occupant::Directory = self.worktree.occupant(path)? {
            return Ok(());
        }
        self.remove::<Sys>(action)?;
        self.worktree.create_directory::<Sys>(path)?;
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
    pub(crate) fn commit<Sys: FsEdit>(self) -> ChangeResult<()> {
        self.commit_after::<Sys, _>(|| Ok(()))
    }

    /// Do `last_step`, which makes a ref name the new commit, and then replace the index
    /// file. The files are put back if either fails.
    pub(crate) fn commit_after<Sys: FsEdit, Done>(
        self,
        last_step: impl FnOnce() -> ChangeResult<Done>,
    ) -> ChangeResult<Done> {
        match self
            .index
            .commit_after::<Sys, _>(self.repository, last_step)
        {
            Ok(done) => {
                self.journal.close::<Sys>();
                Ok(done)
            }
            Err(cause) => Err(self.journal.take_back::<Sys>(cause)),
        }
    }

    /// Put the files back after `cause`, and leave the index file alone.
    pub(crate) fn roll_back<Sys: FsEdit>(self, cause: ChangeError) -> ChangeError {
        self.journal.take_back::<Sys>(cause)
    }
}

#[cfg(test)]
mod tests;
