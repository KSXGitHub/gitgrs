//! Comparing the files of the working directory with the index.

use crate::{
    ChangeResult,
    content::Content,
    filters::{Blob, FileOnDisk, Filters},
    index::is_skipped,
    sparse,
    worktree::{Occupant, Worktree},
};
use gitgrs_git::RepoPath;
use gix::index::{
    Entry, State,
    entry::{Stat, stat},
    fs::Metadata,
};

/// How the file at a path relates to the entry that the index has for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FileState {
    /// There is nothing, which loses nothing when the file is written again.
    Missing,
    Unchanged(Stat),
    Changed,
}

pub(crate) struct Inspector<'repo> {
    worktree: Worktree,
    filters: Filters<'repo>,
    stat_options: stat::Options,
    pub(crate) is_sparse: bool,
}

impl<'repo> Inspector<'repo> {
    pub(crate) fn new(
        repository: &'repo gix::Repository,
        worktree: &Worktree,
        index: &State,
    ) -> ChangeResult<Self> {
        Ok(Self {
            worktree: worktree.clone(),
            filters: Filters::of_worktree(repository, index)?,
            stat_options: repository.stat_options()?,
            is_sparse: sparse::is_enabled(repository),
        })
    }

    /// Whether git takes no notice of the file, whatever it holds. In a sparse checkout,
    /// a marked file that is there is like any other.
    pub(crate) fn is_left_out(&self, path: &RepoPath, entry: &Entry) -> ChangeResult<bool> {
        if !is_skipped(entry) {
            return Ok(false);
        }
        if !self.is_sparse {
            return Ok(true);
        }
        Ok(matches!(
            self.worktree.occupant(path)?,
            Occupant::Nothing | Occupant::BehindObstacle(_),
        ))
    }

    pub(crate) fn file_state(
        &mut self,
        path: &RepoPath,
        entry: &Entry,
        index: &State,
    ) -> ChangeResult<FileState> {
        let content = Content::from(entry);
        let metadata = match self.worktree.occupant(path)? {
            Occupant::Nothing => return Ok(FileState::Missing),
            // What a submodule has checked out is its own business.
            Occupant::Directory if content.is_submodule() => {
                return Ok(FileState::Unchanged(Stat::default()));
            }
            Occupant::BehindObstacle(_) | Occupant::Directory => return Ok(FileState::Changed),
            Occupant::Entry(metadata) => metadata,
        };
        let is_unchanged = self.is_known_unchanged(&metadata, entry, index)
            || self.content(path, &metadata, entry, index)? == Some(content);
        Ok(if is_unchanged {
            FileState::Unchanged(Stat::from_fs(&metadata).unwrap_or_default())
        } else {
            FileState::Changed
        })
    }

    /// Whether the stat data alone proves that the file holds what the entry
    /// names.
    pub(crate) fn is_known_unchanged(
        &self,
        metadata: &Metadata,
        entry: &Entry,
        index: &State,
    ) -> bool {
        let Ok(stat) = Stat::from_fs(metadata) else {
            return false;
        };
        let capabilities = self.worktree.capabilities;
        entry.stat.matches(&stat, self.stat_options)
            && !entry.stat.is_racy(index.timestamp(), self.stat_options)
            && entry
                .mode
                .change_to_match_fs(metadata, capabilities.symlink, capabilities.executable_bit)
                .is_none()
    }

    fn content(
        &mut self,
        path: &RepoPath,
        metadata: &Metadata,
        entry: &Entry,
        index: &State,
    ) -> ChangeResult<Option<Content>> {
        let file = FileOnDisk {
            metadata,
            tracked: Some(entry.mode),
            index,
        };
        self.filters
            .content_of_file(&self.worktree, path, file, Blob::Identify)
    }

    /// Whether the file was written so close to the index that its stat data
    /// proves nothing, and it does not hold what the entry names.
    pub(crate) fn is_racily_changed(
        &mut self,
        path: &RepoPath,
        entry: &Entry,
        index: &State,
    ) -> ChangeResult<bool> {
        if !entry.stat.is_racy(index.timestamp(), self.stat_options) {
            return Ok(false);
        }
        let Occupant::Entry(metadata) = self.worktree.occupant(path)? else {
            return Ok(false);
        };
        let matches =
            Stat::from_fs(&metadata).is_ok_and(|stat| entry.stat.matches(&stat, self.stat_options));
        if !matches {
            return Ok(false);
        }
        let content = self.content(path, &metadata, entry, index)?;
        Ok(content.map(|content| content.id) != Some(entry.id))
    }
}
