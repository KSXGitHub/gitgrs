use crate::{FileChange, FileMode, FileVersion, GitError, GitResult, RepoPath, Repository, Source};
use gitgrs_worker::Cancel;
use gix::{
    bstr::BString,
    dir::entry::Kind,
    index::entry::Mode,
    status::{
        Item, UntrackedFiles,
        index_worktree::Item as WorkDirItem,
        plumbing::index_as_worktree::{Change, ConflictIndexEntry, EntryStatus},
    },
};
use std::collections::HashSet;

/// How the index and the working directory differ from the commit that is checked out.
/// Every list is sorted by path.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Status {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    pub untracked: Vec<FileChange>,
    /// Repositories in the working directory that are not submodules.
    pub nested_repositories: Vec<RepoPath>,
    pub conflicts: Vec<Conflict>,
    /// Submodules whose own files have changed.
    pub dirty_submodules: Vec<RepoPath>,
}

/// A file that a merge could not decide on.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Conflict {
    pub path: RepoPath,
    pub base: Option<FileVersion>,
    pub ours: Option<FileVersion>,
    pub theirs: Option<FileVersion>,
}

impl Status {
    /// Whether a commit would hold anything new.
    #[must_use]
    pub fn has_staged(&self) -> bool {
        !self.staged.is_empty()
    }

    /// Whether a file that git tracks has changed.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.has_staged() || !self.unstaged.is_empty() || !self.conflicts.is_empty()
    }

    fn sort(&mut self) {
        for changes in [&mut self.staged, &mut self.unstaged, &mut self.untracked] {
            changes.sort_by(|left, right| left.path().cmp(&right.path()));
        }
        self.nested_repositories.sort();
        self.dirty_submodules.sort();
        self.conflicts
            .sort_by(|left, right| left.path.cmp(&right.path));
    }
}

impl Repository {
    /// # Errors
    ///
    /// If the repository is bare, something cannot be read, or the job is cancelled.
    pub fn status(&self, cancel: &Cancel) -> GitResult<Status> {
        let local = self.local();
        local.workdir().ok_or(GitError::Bare)?;
        let scan = local
            .status(gix::progress::Discard)?
            .untracked_files(UntrackedFiles::Files)
            .tree_index_track_renames(gix::status::tree_index::TrackRenames::Disabled)
            .index_worktree_rewrites(None)
            .should_interrupt_owned(cancel.shared());
        let status = collect(scan.into_iter(None::<BString>));
        if cancel.is_cancelled() {
            return Err(GitError::Cancelled);
        }
        let mut status = status?;
        status.hide(&hidden_submodules(&local)?);
        status.sort();
        Ok(status)
    }
}

fn collect(items: Result<gix::status::Iter, gix::Error>) -> GitResult<Status> {
    let mut status = Status::default();
    for item in items? {
        match item? {
            Item::TreeIndex(change) => status.staged.extend(read_staged(change)),
            Item::IndexWorktree(item) => status.add(item),
        }
    }
    Ok(status)
}

impl Status {
    fn add(&mut self, item: WorkDirItem) {
        match item {
            WorkDirItem::Modification {
                entry,
                rela_path,
                status,
                ..
            } => self.add_tracked(rela_path.into(), entry.mode, entry.id, status),
            WorkDirItem::DirectoryContents { entry, .. } => {
                self.add_untracked(entry.rela_path.into(), entry.disk_kind);
            }
            // Only reported when looking for renames, which the scan does not.
            WorkDirItem::Rewrite { .. } => {}
        }
    }

    fn add_untracked(&mut self, path: RepoPath, kind: Option<Kind>) {
        let mode = match kind {
            Some(Kind::Repository) => return self.nested_repositories.push(path),
            Some(Kind::Symlink) => FileMode::Symlink,
            Some(Kind::File) => FileMode::Regular,
            // Nothing that git could track.
            Some(Kind::Directory | Kind::Untrackable) | None => return,
        };
        let version = FileVersion {
            path,
            mode,
            source: Source::WorkDir,
        };
        self.untracked.push(FileChange {
            new: Some(version),
            ..FileChange::default()
        });
    }

    fn add_tracked(
        &mut self,
        path: RepoPath,
        mode: Mode,
        id: gix::ObjectId,
        status: EntryStatus<(), gix::submodule::Status>,
    ) {
        let change = match status {
            EntryStatus::Conflict { entries, .. } => {
                return self.conflicts.push(read_conflict(path, *entries));
            }
            EntryStatus::NeedsUpdate(_) => return,
            EntryStatus::IntentToAdd => return self.add_untracked(path, Some(Kind::File)),
            EntryStatus::Change(change) => change,
        };
        let Some(old) = tracked(path, mode, id) else {
            return;
        };
        let present = |mode| {
            Some(FileVersion {
                path: old.path.clone(),
                mode,
                source: Source::WorkDir,
            })
        };
        let new = match change {
            Change::Removed => None,
            Change::Type { worktree_mode } => file_mode(worktree_mode).and_then(present),
            Change::Modification {
                executable_bit_changed: true,
                ..
            } => present(toggle_executable(old.mode)),
            Change::Modification { .. } => present(old.mode),
            Change::SubmoduleModification(state) => {
                if state.changes.is_some_and(|changes| !changes.is_empty()) {
                    self.dirty_submodules.push(old.path.clone());
                }
                let Some(head) = state.checked_out_head_id.filter(|head| *head != id) else {
                    return;
                };
                Some(FileVersion {
                    source: Source::Commit(head.into()),
                    ..old.clone()
                })
            }
        };
        self.unstaged.push(FileChange {
            old: Some(old),
            new,
            is_copy: false,
        });
    }

    fn hide(&mut self, submodules: &HashSet<RepoPath>) {
        if submodules.is_empty() {
            return;
        }
        let is_shown = |path: &RepoPath| !submodules.contains(path);
        self.staged
            .retain(|change| change.path().is_some_and(is_shown));
        self.unstaged
            .retain(|change| change.path().is_some_and(is_shown));
        self.dirty_submodules.retain(is_shown);
    }
}

fn file_mode(mode: Mode) -> Option<FileMode> {
    mode.to_tree_entry_mode()
        .map(|mode| mode.kind())
        .and_then(FileMode::of)
}

fn tracked(path: RepoPath, mode: Mode, id: gix::ObjectId) -> Option<FileVersion> {
    FileVersion::tracked(path, file_mode(mode)?.entry_kind(), id)
}

fn toggle_executable(mode: FileMode) -> FileMode {
    match mode {
        FileMode::Regular => FileMode::Executable,
        FileMode::Executable => FileMode::Regular,
        FileMode::Symlink | FileMode::Submodule => mode,
    }
}

fn read_conflict(path: RepoPath, entries: [Option<ConflictIndexEntry>; 3]) -> Conflict {
    let read = |entry: ConflictIndexEntry| tracked(path.clone(), entry.mode, entry.id);
    let [base, ours, theirs] = entries.map(|entry| entry.and_then(read));
    Conflict {
        path,
        base,
        ours,
        theirs,
    }
}

fn read_staged(change: gix::diff::index::Change) -> Option<FileChange> {
    use gix::diff::index::ChangeRef;
    let (old, new) = match change {
        ChangeRef::Addition {
            location,
            entry_mode,
            id,
            ..
        } => (None, Some((location, entry_mode, id))),
        ChangeRef::Deletion {
            location,
            entry_mode,
            id,
            ..
        } => (Some((location, entry_mode, id)), None),
        ChangeRef::Modification {
            location,
            previous_entry_mode,
            previous_id,
            entry_mode,
            id,
            ..
        } => (
            Some((location.clone(), previous_entry_mode, previous_id)),
            Some((location, entry_mode, id)),
        ),
        // Only reported when looking for renames, which the scan does not.
        ChangeRef::Rewrite { .. } => return None,
    };
    let read = |(path, mode, id): (
        std::borrow::Cow<'_, bstr::BStr>,
        Mode,
        std::borrow::Cow<'_, gix::oid>,
    )| { tracked(path.into_owned().into(), mode, id.into_owned()) };
    let (old, new) = (old.and_then(read), new.and_then(read));
    (old.is_some() || new.is_some()).then_some(FileChange {
        old,
        new,
        is_copy: false,
    })
}

/// Submodules that the configuration keeps out of sight.
fn hidden_submodules(local: &gix::Repository) -> GitResult<HashSet<RepoPath>> {
    let Some(submodules) = local.submodules()? else {
        return Ok(HashSet::new());
    };
    let config = local.config_snapshot();
    let is_hidden = |submodule: &gix::Submodule<'_>| {
        let key = format!("submodule.{}.gitgignore", submodule.name());
        config.boolean(key.as_str()).unwrap_or_default()
    };
    let paths = submodules
        .filter(is_hidden)
        .map(|hidden| hidden.path())
        .filter_map(Result::ok);
    Ok(paths.map(Into::into).collect())
}

#[cfg(test)]
mod tests;
