//! What a transition did to the files, and how it is taken back.

use crate::{
    ChangeError, ChangeResult, Unrestored,
    content::Content,
    filters::{Filters, blob_bytes},
    worktree::{FsEdit, Worktree},
};
use gitgrs_git::RepoPath;
use gitgrs_host::FsRemoveFile;
use gix::index::State;
use std::path::PathBuf;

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
    pub(super) fn close<Sys: FsRemoveFile>(self) {
        for (_, undo) in self.undos {
            if let Undo::PutBack(aside) = undo {
                // One that stays is no reason to call the transition a failure.
                let _ = Sys::remove_file(&aside);
            }
        }
    }

    /// Take every step back after `cause`, and add to it what cannot be restored.
    pub(super) fn take_back<Sys: FsEdit>(mut self, cause: ChangeError) -> ChangeError {
        let mut unrestored = Vec::new();
        while let Some((path, undo)) = self.undos.pop() {
            let kept_as = match &undo {
                Undo::PutBack(aside) => Some(aside.clone()),
                _ => None,
            };
            if let Err(source) = self.undo::<Sys>(&path, undo) {
                unrestored.push(Unrestored {
                    path: self.worktree.absolute(&path),
                    kept_as,
                    source: Box::new(source),
                });
            }
        }
        cause.with_unrestored(unrestored)
    }

    fn undo<Sys: FsEdit>(&mut self, path: &RepoPath, undo: Undo) -> ChangeResult<()> {
        match undo {
            Undo::Remove => self.worktree.remove_submodule::<Sys>(path),
            Undo::CreateDirectory => self.worktree.create_directory::<Sys>(path),
            Undo::Restore(content) => self.restore::<Sys>(path, content),
            Undo::PutBack(aside) => self.worktree.put_back::<Sys>(path, &aside),
        }
    }

    fn restore<Sys: FsEdit>(&mut self, path: &RepoPath, content: Content) -> ChangeResult<()> {
        let filters = match &mut self.filters {
            Some(filters) => filters,
            none => none.insert(Filters::of_index(self.repository, &self.previous)?),
        };
        let blob = blob_bytes(self.repository, content)?;
        let mut smudged = filters.smudge(path, content, &blob)?;
        self.worktree
            .write::<Sys>(path, content.mode, &mut smudged)?;
        Ok(())
    }
}
