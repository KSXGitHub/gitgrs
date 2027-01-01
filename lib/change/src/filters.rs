//! Converting between a file of the working directory and the blob that git
//! stores for it: line endings, encodings, and the programs that the user
//! configured as filters.

use crate::{ChangeError, ChangeResult, content::Content, index::is_file_mode, worktree::Worktree};
use gitgrs_git::{GitError, RepoPath};
use gix::{
    ObjectId,
    filter::{
        Pipeline,
        plumbing::{
            driver::apply::Delay,
            pipeline::convert::{ToGitOutcome, ToWorktreeOutcome, to_worktree},
        },
    },
    index::{State, entry::Mode, fs::Metadata},
    objs::{self, Kind},
    progress::Discard,
    worktree::stack::state::attributes::Source,
};
use std::{
    fs::File,
    io::{self, Read},
    sync::atomic::AtomicBool,
};

pub(crate) struct Filters<'repo>(Pipeline<'repo>);

/// What to do with the blob that a file converts to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Blob {
    Identify,
    Store,
}

impl<'repo> Filters<'repo> {
    fn new(
        repository: &'repo gix::Repository,
        index: &State,
        source: Source,
    ) -> ChangeResult<Self> {
        let attributes = repository.attributes_only(index, source)?.detach();
        Ok(Self(Pipeline::new(repository, attributes)?))
    }

    /// For reading files: the attributes are those of the working directory.
    pub(crate) fn of_worktree(
        repository: &'repo gix::Repository,
        index: &State,
    ) -> ChangeResult<Self> {
        Self::new(repository, index, Source::WorktreeThenIdMapping)
    }

    /// For writing files: the attributes are those of `index`, which has to be
    /// the one that will describe the files.
    pub(crate) fn of_index(
        repository: &'repo gix::Repository,
        index: &State,
    ) -> ChangeResult<Self> {
        Self::new(repository, index, Source::IdMappingThenWorktree)
    }

    /// The file's content as git would store it.
    fn clean<Source: Read>(
        &mut self,
        path: &RepoPath,
        source: Source,
        index: &State,
    ) -> ChangeResult<ToGitOutcome<'_, Source>> {
        Ok(self.0.convert_to_git(source, path.as_path(), index)?)
    }

    pub(crate) fn clean_bytes(
        &mut self,
        path: &RepoPath,
        bytes: &[u8],
        index: &State,
    ) -> ChangeResult<Vec<u8>> {
        let mut cleaned = Vec::new();
        self.clean(path, bytes, index)?
            .read_to_end(&mut cleaned)
            .map_err(ChangeError::file(path.as_path()))?;
        Ok(cleaned)
    }

    /// The blob as it belongs in the working directory.
    pub(crate) fn smudge<'bytes>(
        &mut self,
        path: &RepoPath,
        content: Content,
        blob: &'bytes [u8],
    ) -> ChangeResult<Smudged<'bytes, '_>> {
        if !is_file_mode(content.mode) {
            return Ok(Smudged(ToWorktreeOutcome::Unchanged(blob)));
        }
        self.0.driver_context_mut().blob = Some(content.id);
        let options = to_worktree::Options {
            can_delay: Delay::Forbid,
            ..Default::default()
        };
        Ok(Smudged(self.0.convert_to_worktree(
            blob,
            path.as_bstr(),
            options,
        )?))
    }

    pub(crate) fn smudge_bytes(
        &mut self,
        path: &RepoPath,
        content: Content,
        blob: &[u8],
    ) -> ChangeResult<Vec<u8>> {
        let mut smudged = Vec::new();
        self.smudge(path, content, blob)?
            .read_to_end(&mut smudged)
            .map_err(ChangeError::file(path.as_path()))?;
        Ok(smudged)
    }

    /// What git would hold for the entry that `metadata` describes, or nothing
    /// for a directory, a socket and the like.
    ///
    /// `tracked` is the mode in the index, which stands in for what the file
    /// system cannot express.
    pub(crate) fn content_of_file(
        &mut self,
        worktree: &Worktree,
        path: &RepoPath,
        file: FileOnDisk<'_>,
        blob: Blob,
    ) -> ChangeResult<Option<Content>> {
        let Some(mode) = mode_on_disk(worktree, file.metadata, file.tracked) else {
            return Ok(None);
        };
        let absolute = worktree.absolute(path);
        let fail = || ChangeError::file(absolute.clone());
        let hash = self.0.repo().object_hash();
        let id = if mode == Mode::SYMLINK {
            let target = worktree.read(path, file.metadata)?;
            keep(self.0.repo(), &target, blob)?
        } else {
            let source = File::open(&absolute).map_err(fail())?;
            let repository = self.0.repo();
            let size = file.metadata.len();
            match (self.clean(path, source, file.index)?, blob) {
                (ToGitOutcome::Unchanged(mut source), Blob::Identify) => {
                    let never = AtomicBool::new(false);
                    let hashed = objs::compute_stream_hash(
                        hash,
                        Kind::Blob,
                        &mut source,
                        size,
                        &mut Discard,
                        &never,
                    );
                    hashed?
                }
                (mut cleaned, _) => {
                    let mut bytes = Vec::new();
                    cleaned.read_to_end(&mut bytes).map_err(fail())?;
                    keep(repository, &bytes, blob)?
                }
            }
        };
        Ok(Some(Content { mode, id }))
    }
}

fn keep(repository: &gix::Repository, bytes: &[u8], blob: Blob) -> ChangeResult<ObjectId> {
    Ok(match blob {
        Blob::Identify => objs::compute_hash(repository.object_hash(), Kind::Blob, bytes)?,
        Blob::Store => repository.write_blob(bytes)?.detach(),
    })
}

/// A file as `lstat` described it, and what the index knows about its path.
#[derive(Clone, Copy)]
pub(crate) struct FileOnDisk<'state> {
    pub(crate) metadata: &'state Metadata,
    pub(crate) tracked: Option<Mode>,
    pub(crate) index: &'state State,
}

/// What git would call a file, or nothing for what it cannot hold.
pub(crate) fn mode_on_disk(
    worktree: &Worktree,
    metadata: &Metadata,
    tracked: Option<Mode>,
) -> Option<Mode> {
    if metadata.is_symlink() {
        return Some(Mode::SYMLINK);
    }
    if !metadata.is_file() {
        return None;
    }
    Some(match tracked {
        Some(Mode::SYMLINK) if !worktree.capabilities.symlink => Mode::SYMLINK,
        Some(Mode::FILE_EXECUTABLE) if !worktree.capabilities.executable_bit => {
            Mode::FILE_EXECUTABLE
        }
        _ if worktree.capabilities.executable_bit && metadata.is_executable() => {
            Mode::FILE_EXECUTABLE
        }
        _ => Mode::FILE,
    })
}

/// A reader of the converted blob, which a filter program may still be writing.
pub(crate) struct Smudged<'bytes, 'pipeline>(ToWorktreeOutcome<'bytes, 'pipeline>);

impl Read for Smudged<'_, '_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

/// The bytes of the blob that an entry names.
pub(crate) fn blob_bytes(repository: &gix::Repository, content: Content) -> ChangeResult<Vec<u8>> {
    let mut blob = repository
        .find_object(content.id)?
        .try_into_blob()
        .map_err(GitError::from)
        .map_err(ChangeError::Git)?;
    Ok(blob.take_data())
}
