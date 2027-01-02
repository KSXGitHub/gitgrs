use crate::{FileChange, FileVersion, GitError, GitResult, RepoPath, Repository, TreeId};
use bstr::{BString, ByteVec};
use gitgrs_worker::Cancel;
use gix::{diff::Rewrites, object::tree::diff::Change};
use std::ops::ControlFlow;

/// What a directory of a commit holds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TreeEntry {
    Directory { path: RepoPath, tree: TreeId },
    File(FileVersion),
}

impl TreeEntry {
    #[must_use]
    pub fn path(&self) -> &RepoPath {
        match self {
            Self::Directory { path, .. } => path,
            Self::File(version) => &version.path,
        }
    }
}

impl Repository {
    /// What is directly in a directory, in git's order. The root has an empty path.
    ///
    /// # Errors
    ///
    /// If the tree cannot be read.
    pub fn directory(&self, tree: TreeId, path: &RepoPath) -> GitResult<Vec<TreeEntry>> {
        let local = self.local();
        let tree = local.find_tree(tree.object_id())?;
        let mut entries = Vec::new();
        for entry in tree.iter() {
            let entry = entry?;
            let id = entry.object_id();
            let path = join(path, entry.filename());
            let entry = match FileVersion::tracked(path.clone(), entry.kind(), id) {
                Some(version) => TreeEntry::File(version),
                None => TreeEntry::Directory {
                    path,
                    tree: id.into(),
                },
            };
            entries.push(entry);
        }
        Ok(entries)
    }

    /// The files that differ between two trees, by path. `diff.renames` and
    /// `diff.renameLimit` say how hard to look for renames.
    ///
    /// # Errors
    ///
    /// If a tree cannot be read, or the job is cancelled.
    pub fn tree_changes(
        &self,
        old: TreeId,
        new: TreeId,
        cancel: &Cancel,
    ) -> GitResult<Vec<FileChange>> {
        let mut local = self.local();
        local.object_cache_size_if_unset(OBJECT_CACHE);
        let new = local.find_tree(new.object_id())?;
        let old = local.find_tree(old.object_id())?;
        let compare = |rewrites: Option<Rewrites>| {
            let mut changes = Vec::new();
            let mut comparison = old.changes()?;
            if rewrites.is_some() {
                comparison.options(|options| {
                    options.track_rewrites(rewrites);
                });
            }
            comparison.for_each_to_obtain_tree(&new, |change| {
                changes.extend(read_change(change));
                Ok::<_, gix::Error>(if cancel.is_cancelled() {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                })
            })?;
            Ok::<_, GitError>(changes)
        };
        // The search for renames reads files, and one that is not there says nothing about the
        // others. A renamed file that is the same as before is found without being read.
        let compared = compare(None).or_else(|_| compare(Some(ONLY_IDENTICAL)));
        if cancel.is_cancelled() {
            return Err(GitError::Cancelled);
        }
        let mut changes = compared?;
        changes.sort_by(|left, right| left.path().cmp(&right.path()));
        Ok(changes)
    }
}

const ONLY_IDENTICAL: Rewrites = Rewrites {
    copies: None,
    percentage: None,
    limit: 0,
    track_empty: false,
};

/// Enough for the directories of a large project.
const OBJECT_CACHE: usize = 32 << 20;

fn join(directory: &RepoPath, name: &[u8]) -> RepoPath {
    let mut path = BString::from(directory.as_bstr());
    if !path.is_empty() {
        path.push_byte(b'/');
    }
    path.push_str(name);
    path.into()
}

/// `None` for a directory, since git lists the files in it on their own.
fn read_change(change: Change<'_, '_, '_>) -> Option<FileChange> {
    let (old, new, is_copy) = match change {
        Change::Addition {
            location,
            entry_mode,
            id,
            ..
        } => (None, Some((location, entry_mode, id)), false),
        Change::Deletion {
            location,
            entry_mode,
            id,
            ..
        } => (Some((location, entry_mode, id)), None, false),
        Change::Modification {
            location,
            previous_entry_mode,
            previous_id,
            entry_mode,
            id,
        } => (
            Some((location, previous_entry_mode, previous_id)),
            Some((location, entry_mode, id)),
            false,
        ),
        Change::Rewrite {
            source_location,
            source_entry_mode,
            source_id,
            location,
            entry_mode,
            id,
            copy,
            ..
        } => (
            Some((source_location, source_entry_mode, source_id)),
            Some((location, entry_mode, id)),
            copy,
        ),
    };
    let read = |(path, mode, id): (&bstr::BStr, gix::objs::tree::EntryMode, gix::Id<'_>)| {
        FileVersion::tracked(path, mode.kind(), id.detach())
    };
    let (old, new) = (old.and_then(read), new.and_then(read));
    (old.is_some() || new.is_some()).then_some(FileChange { old, new, is_copy })
}

#[cfg(test)]
mod tests;
