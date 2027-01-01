//! Writing content that somebody else put together, such as a file of which only
//! some lines are staged.

use crate::{
    ChangeError, ChangeResult,
    content::{Content, Staged},
    discard::staged_content,
    filters::{Filters, mode_on_disk},
    index::{LockedIndex, snapshot, staged_entry},
    staging::displace,
    worktree::{FsEdit, Occupant, Worktree},
};
use gitgrs_git::{BlobId, FileMode, RepoPath, Repository};
use gitgrs_host::{Host, IoCopy};
use gix::{
    ObjectId,
    index::entry::Mode,
    objs::{self, Kind},
};
use std::collections::BTreeMap;

/// The id that git gives to these bytes, which tells two contents of a file apart.
pub fn content_id(repository: &Repository, bytes: &[u8]) -> ChangeResult<BlobId> {
    hash(&repository.local(), bytes)
}

fn hash(local: &gix::Repository, bytes: &[u8]) -> ChangeResult<BlobId> {
    Ok(objs::compute_hash(local.object_hash(), Kind::Blob, bytes)?.into())
}

/// What staging a regular file with these bytes would store: the filters for its
/// path are applied.
pub fn to_index_content(
    repository: &Repository,
    path: &RepoPath,
    bytes: &[u8],
) -> ChangeResult<Vec<u8>> {
    let local = repository.local();
    let index = snapshot(&local)?;
    Filters::of_worktree(&local, &index)?.clean_bytes(path, bytes, &index)
}

/// What checking out a regular file with this stored content would write: the
/// filters for its path are applied in reverse.
pub fn to_worktree_content(
    repository: &Repository,
    path: &RepoPath,
    bytes: &[u8],
) -> ChangeResult<Vec<u8>> {
    let local = repository.local();
    let index = snapshot(&local)?;
    let content = Content {
        mode: Mode::FILE,
        id: hash(&local, bytes)?.object_id(),
    };
    Filters::of_index(&local, &index)?.smudge_bytes(path, content, bytes)
}

/// Make the index hold a file, whose bytes are stored as they are.
///
/// `expected` is the blob that the bytes were derived from, and nothing for a file
/// that the index does not hold yet. If the index holds something else by now,
/// nothing is written and the error is [`ChangeError::ContentMoved`].
pub fn write_index_content(
    repository: &Repository,
    path: &RepoPath,
    expected: Option<BlobId>,
    bytes: &[u8],
    mode: FileMode,
) -> ChangeResult<BlobId> {
    write_index_content_on::<Host>(repository, path, expected, bytes, mode)
}

fn write_index_content_on<Sys: IoCopy>(
    repository: &Repository,
    path: &RepoPath,
    expected: Option<BlobId>,
    bytes: &[u8],
    mode: FileMode,
) -> ChangeResult<BlobId> {
    if mode == FileMode::Submodule {
        return Err(ChangeError::Submodule(path.clone()));
    }
    let local = repository.local();
    let mode = Content::of_tree_entry(
        mode.entry_kind().into(),
        ObjectId::null(local.object_hash()),
    )
    .mode;
    Worktree::of(&local)?.check_name(path, mode)?;
    let mut index = LockedIndex::acquire(&local)?;
    let current = staged_content(index.state(), path)?;
    if current.map(|content| content.id) != expected.map(BlobId::object_id) {
        return Err(ChangeError::ContentMoved(path.clone()));
    }
    let id = local.write_blob(bytes)?.detach();
    let content = Staged::Content(Content { mode, id });
    let mut staged = BTreeMap::from([(path.clone(), content)]);
    displace(index.state(), &mut staged);
    index.stage(&staged);
    index.refresh(&local, [path])?;
    index.commit::<Sys>(&local)?;
    Ok(id.into())
}

/// Overwrite a file of the working directory, or the destination of a symbolic link,
/// with bytes that need no filter any more.
///
/// `expected` is the [`content_id`] of the bytes that the file held when the new ones
/// were derived from them, and nothing for a file that did not exist. If it holds
/// something else by now, nothing is written and the error is
/// [`ChangeError::ContentMoved`].
pub fn write_worktree_content(
    repository: &Repository,
    path: &RepoPath,
    expected: Option<BlobId>,
    bytes: &[u8],
) -> ChangeResult<()> {
    write_worktree_content_on::<Host>(repository, path, expected, bytes)
}

fn write_worktree_content_on<Sys: FsEdit>(
    repository: &Repository,
    path: &RepoPath,
    expected: Option<BlobId>,
    bytes: &[u8],
) -> ChangeResult<()> {
    let local = repository.local();
    let index = snapshot(&local)?;
    let worktree = Worktree::of(&local)?;
    let tracked = staged_entry(&index, path.as_bstr()).map(|entry| entry.mode);
    let (mode, current) = match worktree.occupant(path)? {
        Occupant::Entry(metadata) => {
            let mode = mode_on_disk(&worktree, &metadata, tracked)
                .ok_or_else(|| ChangeError::Untrackable(path.clone()))?;
            let bytes = worktree.read(path, &metadata)?;
            (mode, Some(hash(&local, &bytes)?))
        }
        Occupant::Nothing => (tracked.unwrap_or(Mode::FILE), None),
        Occupant::Directory | Occupant::BehindObstacle(_) => {
            return Err(ChangeError::ContentMoved(path.clone()));
        }
    };
    if current != expected {
        return Err(ChangeError::ContentMoved(path.clone()));
    }
    if mode == Mode::COMMIT {
        return Err(ChangeError::Submodule(path.clone()));
    }
    worktree.check_name(path, mode)?;
    worktree.write::<Sys>(path, mode, &mut &*bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests;
