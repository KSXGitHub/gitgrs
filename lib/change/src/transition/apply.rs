//! Carrying out a plan, and taking it back when a step fails.

use super::{
    check,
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
use gix::index::{State, entry::Stat, fs::Metadata};

/// A transition that is done but for the index file.
pub(crate) struct Applied<'repo> {
    repository: &'repo gix::Repository,
    worktree: Worktree,
    /// In the order in which they were carried out.
    done: Vec<Done>,
    /// What the index held before.
    previous: State,
    index: LockedIndex,
}

/// Something that was done to a file, and what undoes it.
struct Done {
    path: RepoPath,
    undo: Undo,
}

enum Undo {
    Remove,
    Restore(Content),
    /// The user gave up what was there.
    Nothing,
}

pub(super) fn execute<'repo>(
    repository: &'repo gix::Repository,
    plan: Plan,
    mut index: LockedIndex,
    cancel: &Cancel,
) -> ChangeResult<Applied<'repo>> {
    let previous = index.state().clone();
    index.stage(&plan.staged);
    for path in &plan.skipped {
        index.skip_worktree(path);
    }
    let mut applied = Applied {
        repository,
        worktree: Worktree::of(repository)?,
        done: Vec::new(),
        previous,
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
            self.worktree.remove(path)?;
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
        if let Before::Unchanged { content, .. } = action.before
            && content.is_submodule()
        {
            self.worktree.remove_submodule(&action.path)?;
        } else {
            self.worktree.remove(&action.path)?;
        }
        self.push_done(action);
        Ok(())
    }

    fn push_done(&mut self, action: &Action) {
        let undo = match (action.before, action.after) {
            (Before::Whatever, _) => Undo::Nothing,
            (Before::Unchanged { content, .. }, _) => Undo::Restore(content),
            (_, Some(_)) => Undo::Remove,
            (_, None) => Undo::Nothing,
        };
        self.done.push(Done {
            path: action.path.clone(),
            undo,
        });
    }

    fn write(
        &mut self,
        filters: &mut Filters<'_>,
        action: &Action,
        content: Content,
    ) -> ChangeResult<Option<Metadata>> {
        let path = &action.path;
        if content.is_submodule() {
            if let Before::Unchanged { content, .. } = action.before
                && !content.is_submodule()
            {
                self.worktree.remove(path)?;
                self.push_done(action);
            }
            self.worktree.create_directory(path)?;
            return Ok(None);
        }
        if matches!(self.worktree.occupant(path)?, Occupant::Directory) {
            self.worktree.remove_hollow_directory(path)?;
        }
        let blob = blob_bytes(self.repository, content)?;
        let mut smudged = filters.smudge(path, content, &blob)?;
        let metadata = self.worktree.write(path, content.mode, &mut smudged)?;
        self.push_done(action);
        Ok(Some(metadata))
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
        let Self {
            repository,
            worktree,
            done,
            previous,
            index,
        } = self;
        index
            .commit(repository)
            .map_err(|cause| undo(repository, &worktree, &previous, &done, cause))
    }

    /// Put the files back after `cause`, and leave the index file alone.
    pub(crate) fn roll_back(self, cause: ChangeError) -> ChangeError {
        undo(
            self.repository,
            &self.worktree,
            &self.previous,
            &self.done,
            cause,
        )
    }
}

fn undo(
    repository: &gix::Repository,
    worktree: &Worktree,
    previous: &State,
    done: &[Done],
    cause: ChangeError,
) -> ChangeError {
    let unrestored = |cause: ChangeError, path: &RepoPath, source| ChangeError::Unrestored {
        cause: Box::new(cause),
        path: worktree.absolute(path),
        source: Box::new(source),
    };
    let mut filters = match Filters::of_index(repository, previous) {
        Ok(filters) => filters,
        Err(source) => return unrestored(cause, &RepoPath::default(), source),
    };
    // Every file that can be restored is, and the first that cannot is reported.
    let mut first_failure = None;
    for Done { path, undo } in done.iter().rev() {
        let outcome = match *undo {
            Undo::Nothing => Ok(()),
            Undo::Remove => worktree.remove(path),
            Undo::Restore(content) => restore(repository, worktree, &mut filters, path, content),
        };
        if let Err(source) = outcome {
            first_failure.get_or_insert((path, source));
        }
    }
    match first_failure {
        None => cause,
        Some((path, source)) => unrestored(cause, path, source),
    }
}

fn restore(
    repository: &gix::Repository,
    worktree: &Worktree,
    filters: &mut Filters<'_>,
    path: &RepoPath,
    content: Content,
) -> ChangeResult<()> {
    if content.is_submodule() {
        return worktree.create_directory(path);
    }
    let blob = blob_bytes(repository, content)?;
    let mut smudged = filters.smudge(path, content, &blob)?;
    worktree.write(path, content.mode, &mut smudged)?;
    Ok(())
}
