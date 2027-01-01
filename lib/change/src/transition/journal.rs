//! What a transition did to the files, and how it is taken back.

use crate::{
    ChangeError, ChangeResult,
    content::Content,
    filters::{Filters, blob_bytes},
    worktree::Worktree,
};
use gitgrs_git::RepoPath;
use gix::index::State;
use std::{fs, path::PathBuf};

/// What undoes one step.
pub(super) enum Undo {
    /// Delete a new file, or the directory of a new submodule.
    Remove,
    CreateDirectory,
    /// Write what the old index named.
    Restore(Content),
    /// Give a file its old path. Its content may exist nowhere else.
    PutBack(PathBuf),
}

pub(super) struct Journal<'repo> {
    repository: &'repo gix::Repository,
    worktree: Worktree,
    /// What the index held before the transition.
    previous: State,
    /// The filters of [`Self::previous`], once there is a file to restore.
    filters: Option<Filters<'repo>>,
    /// In the order of the steps.
    undos: Vec<(RepoPath, Undo)>,
}

impl<'repo> Journal<'repo> {
    pub(super) fn new(
        repository: &'repo gix::Repository,
        worktree: Worktree,
        previous: State,
    ) -> Self {
        Self {
            repository,
            worktree,
            previous,
            filters: None,
            undos: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, path: &RepoPath, undo: Undo) {
        self.undos.push((path.clone(), undo));
    }

    /// Delete the files that were kept to be put back.
    pub(super) fn close(self) {
        for (_, undo) in self.undos {
            if let Undo::PutBack(aside) = undo {
                // One that stays is no reason to call the transition a failure.
                let _ = fs::remove_file(aside);
            }
        }
    }

    /// Take every step back after `cause`, and add to it the first failure to do so.
    pub(super) fn take_back(mut self, cause: ChangeError) -> ChangeError {
        let mut first_failure = None;
        while let Some((path, undo)) = self.undos.pop() {
            if let Err(source) = self.undo(&path, undo) {
                first_failure.get_or_insert((path, source));
            }
        }
        match first_failure {
            None => cause,
            Some((path, source)) => ChangeError::Unrestored {
                cause: Box::new(cause),
                path: self.worktree.absolute(&path),
                source: Box::new(source),
            },
        }
    }

    fn undo(&mut self, path: &RepoPath, undo: Undo) -> ChangeResult<()> {
        match undo {
            Undo::Remove => self.worktree.remove_submodule(path),
            Undo::CreateDirectory => self.worktree.create_directory(path),
            Undo::Restore(content) => self.restore(path, content),
            Undo::PutBack(aside) => self.worktree.put_back(path, &aside),
        }
    }

    fn restore(&mut self, path: &RepoPath, content: Content) -> ChangeResult<()> {
        let filters = match &mut self.filters {
            Some(filters) => filters,
            none => none.insert(Filters::of_index(self.repository, &self.previous)?),
        };
        let blob = blob_bytes(self.repository, content)?;
        let mut smudged = filters.smudge(path, content, &blob)?;
        self.worktree.write(path, content.mode, &mut smudged)?;
        Ok(())
    }
}
