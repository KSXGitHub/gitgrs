use super::Status;
use crate::{GitError, GitResult, RepoPath, error::system_error, status::read_staged};
use bstr::{BStr, BString, ByteSlice};
use gitgrs_worker::Cancel;
use gix::{
    diff::index::Action,
    index::{Entry, State, entry::Mode},
    status::{
        Submodule,
        index_worktree::{BuiltinSubmoduleStatus, Options},
        plumbing::{
            index_as_worktree::traits::{CompareBlobs, FastEq, ReadData},
            index_as_worktree_with_renames::{self as with_renames, VisitEntry},
        },
        tree_index::TrackRenames,
    },
};
use std::{collections::BTreeSet, io, path::Path, thread};

/// Compare the commit, the index and the working directory. What may not be read counts as
/// changed, and what may not even be looked at is left out, as git does it.
pub(super) fn scan(local: &gix::Repository, cancel: &Cancel) -> GitResult<Status> {
    let index = local.index_or_empty()?;
    let tree = local.head_tree_id_or_empty()?.detach();
    let shared = local.clone().into_sync();
    let (staged, status) = thread::scope(|scope| {
        let compare = || staged(&shared.to_thread_local(), &tree, &index, cancel);
        let compare = thread::Builder::new()
            .name("gitgrs-staged".to_owned())
            .spawn_scoped(scope, compare);
        let status = scan_work_dir(local, &index, cancel);
        let staged = compare.map(thread::ScopedJoinHandle::join);
        (staged, status)
    });
    // Without another thread, this one does it.
    let staged = match staged {
        Ok(Ok(staged)) => staged,
        Ok(Err(_)) | Err(_) => self::staged(local, &tree, &index, cancel),
    };
    Ok(Status {
        staged: staged?,
        ..status?
    })
}

fn staged(
    local: &gix::Repository,
    tree: &gix::oid,
    index: &State,
    cancel: &Cancel,
) -> GitResult<Vec<crate::FileChange>> {
    let mut staged = Vec::new();
    local.tree_index_status(tree, index, None, TrackRenames::Disabled, |change, _, _| {
        staged.extend(read_staged(change));
        Ok(if cancel.is_cancelled() {
            Action::Break(())
        } else {
            Action::Continue(())
        })
    })?;
    Ok(staged)
}

fn scan_work_dir(local: &gix::Repository, index: &State, cancel: &Cancel) -> GitResult<Status> {
    let error = match compare_work_dir(local, index, &[], cancel) {
        Err(GitError::Library(error)) if is_denied(&error) => error,
        result => return result,
    };
    let closed = local
        .workdir()
        .and_then(|root| closed_directories(root, index));
    let Some(closed) = closed.filter(|closed| !closed.is_empty()) else {
        return Err(error.into());
    };
    let status = compare_work_dir(local, index, &closed, cancel)?;
    Ok(Status {
        closed_directories: closed,
        ..status
    })
}

/// Compare the index with the working directory, apart from some directories.
fn compare_work_dir(
    local: &gix::Repository,
    index: &State,
    without: &[RepoPath],
    cancel: &Cancel,
) -> GitResult<Status> {
    let walk = local.dirwalk_options()?;
    let options = Options {
        dirwalk_options: Some(walk.emit_untracked(gix::dir::walk::EmissionMode::Matching)),
        ..Options::default()
    };
    let patterns = without.iter().map(|directory| {
        let mut pattern = BString::from(":(top,literal,exclude)");
        pattern.extend_from_slice(directory.as_bstr());
        pattern
    });
    let root = local.workdir().ok_or(GitError::Bare)?;
    let mut visitor = Visitor {
        status: Status::default(),
        root,
    };
    local.index_worktree_status(
        index,
        patterns,
        &mut visitor,
        Compare {
            inner: FastEq,
            index,
            root,
        },
        BuiltinSubmoduleStatus::new(local.clone().into_sync(), Submodule::default())?,
        &mut gix::progress::Discard,
        cancel.flag(),
        options,
    )?;
    Ok(visitor.status)
}

/// The directories above tracked files that the user may not enter. Nothing if the working
/// directory itself is one of them.
fn closed_directories(root: &Path, index: &State) -> Option<Vec<RepoPath>> {
    let mut closed = BTreeSet::new();
    let mut known = BTreeSet::new();
    for entry in index.entries() {
        let path = entry.path(index);
        if !known.insert(directory_of(path)) {
            continue;
        }
        let Some(directory) = closed_above(root, path) else {
            continue;
        };
        if directory.is_empty() {
            return None;
        }
        closed.insert(RepoPath::from(directory.to_owned()));
    }
    Some(closed.into_iter().collect())
}

/// The outermost directory above a file that the user may not enter.
fn closed_above<'path>(root: &Path, path: &'path BStr) -> Option<&'path BStr> {
    let ends = path.find_iter("/").chain([path.len()]);
    let mut steps = ends.filter_map(|end| path.get(..end));
    let blocked = steps.find(|step| {
        let found = root.join(step.to_path_lossy()).symlink_metadata();
        found.is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied)
    });
    blocked.map(ByteSlice::as_bstr).map(directory_of)
}

fn directory_of(path: &BStr) -> &BStr {
    let (directory, _) = path.rsplit_once_str("/").unwrap_or_default();
    directory.as_bstr()
}

fn is_denied(error: &gix::Error) -> bool {
    let cause = system_error(error);
    cause.is_some_and(|cause| cause.kind() == io::ErrorKind::PermissionDenied)
}

struct Visitor<'root> {
    status: Status,
    root: &'root Path,
}

impl<'index> VisitEntry<'index> for Visitor<'_> {
    type ContentChange = ();
    type SubmoduleStatus = gix::submodule::Status;

    fn visit_entry(
        &mut self,
        entry: with_renames::Entry<'index, Self::ContentChange, Self::SubmoduleStatus>,
    ) {
        self.status.add(entry.into(), self.root);
    }
}

/// Compares like the one inside, but takes a file that may not be read for a changed one, and
/// so what is not a file at all, such as a named pipe.
#[derive(Clone)]
struct Compare<'scan, Inner> {
    inner: Inner,
    index: &'scan State,
    root: &'scan Path,
}

impl<Inner> Compare<'_, Inner> {
    /// The library finds out about the other modes by itself.
    fn is_irregular(&self, entry: &Entry) -> bool {
        let path = || self.root.join(entry.path(self.index).to_path_lossy());
        entry.mode == Mode::FILE_EXECUTABLE
            && path()
                .symlink_metadata()
                .is_ok_and(|metadata| !metadata.is_file())
    }
}

impl<Inner: CompareBlobs<Output = ()>> CompareBlobs for Compare<'_, Inner> {
    type Output = ();

    fn compare_blobs<'data, 'buffer>(
        &mut self,
        entry: &Entry,
        size: u64,
        data: impl ReadData<'data>,
        buffer: &mut Vec<u8>,
    ) -> gix::Result<Option<()>> {
        if self.is_irregular(entry) {
            return Ok(Some(()));
        }
        match self.inner.compare_blobs(entry, size, data, buffer) {
            Err(error) if is_denied(&error) => Ok(Some(())),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests;
