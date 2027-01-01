//! Trees: writing the one that an index describes, and looking a file up.

use crate::{ChangeResult, content::Content, index::refuse_unresolved};
use bstr::{BStr, BString, ByteSlice};
use gitgrs_git::{RepoPath, TreeId};
use gix::{
    ObjectId,
    index::{Entry, State, entry::Flags},
    objs::{
        Tree,
        tree::{self, EntryKind, EntryMode},
    },
};
use std::collections::{HashMap, hash_map};

/// Store what the index holds as a tree, and return its id.
pub(crate) fn write_tree(local: &gix::Repository, index: &State) -> ChangeResult<TreeId> {
    refuse_unresolved(index)?;
    let writer = Writer { local, index };
    Ok(match writer.directory(index.entries(), 0)? {
        Some(id) => id.into(),
        None => local.write_object(Tree::empty())?.detach().into(),
    })
}

/// Looks files up in a tree. It reads each directory once and keeps it, because git's
/// own format can only be searched from the start.
pub(crate) struct TreeReader<'repo> {
    repository: &'repo gix::Repository,
    root: TreeId,
    directories: HashMap<ObjectId, Directory>,
}

type Directory = HashMap<BString, (EntryMode, ObjectId)>;

impl<'repo> TreeReader<'repo> {
    pub(crate) fn new(repository: &'repo gix::Repository, root: TreeId) -> Self {
        Self {
            repository,
            root,
            directories: HashMap::new(),
        }
    }

    /// What the tree holds at a path, unless it is a directory.
    pub(crate) fn file(&mut self, path: &RepoPath) -> ChangeResult<Option<Content>> {
        let mut mode = EntryMode::from(EntryKind::Tree);
        let mut id = self.root.object_id();
        for name in path.as_bstr().split_str("/") {
            if !mode.is_tree() {
                return Ok(None);
            }
            let Some(&entry) = self.directory(id)?.get(name.as_bstr()) else {
                return Ok(None);
            };
            (mode, id) = entry;
        }
        Ok((!mode.is_tree()).then(|| Content::of_tree_entry(mode, id)))
    }

    fn directory(&mut self, id: ObjectId) -> ChangeResult<&Directory> {
        Ok(match self.directories.entry(id) {
            hash_map::Entry::Occupied(known) => known.into_mut(),
            hash_map::Entry::Vacant(unknown) => {
                let tree = self.repository.find_tree(id)?;
                let entries = tree.decode()?.entries.into_iter();
                let directory = entries
                    .map(|entry| {
                        (
                            entry.filename.to_owned(),
                            (entry.mode, entry.oid.to_owned()),
                        )
                    })
                    .collect();
                unknown.insert(directory)
            }
        })
    }
}

struct Writer<'run> {
    local: &'run gix::Repository,
    index: &'run State,
}

impl Writer<'_> {
    /// The name of the entry below the directory whose path takes up `depth` bytes,
    /// and whether that is a directory too.
    fn name(&self, entry: &Entry, depth: usize) -> (&BStr, bool) {
        let rest = entry.path(self.index).get(depth..).unwrap_or_default();
        match rest.split_once_str("/") {
            Some((directory, _)) => (directory.as_bstr(), true),
            None => (rest.as_bstr(), false),
        }
    }

    /// Store a directory, unless nothing in it is ready to be committed.
    fn directory(&self, entries: &[Entry], depth: usize) -> ChangeResult<Option<ObjectId>> {
        let mut children = Vec::new();
        for group in entries.chunk_by(|one, other| self.name(one, depth) == self.name(other, depth))
        {
            let Some(first) = group.first() else { continue };
            let (name, is_directory) = self.name(first, depth);
            let (mode, id) = if is_directory {
                let below = depth.saturating_add(name.len()).saturating_add(1);
                match self.directory(group, below)? {
                    Some(id) => (EntryKind::Tree.into(), id),
                    None => continue,
                }
            } else if first.flags.contains(Flags::INTENT_TO_ADD) {
                continue;
            } else {
                match first.mode.to_tree_entry_mode() {
                    Some(mode) => (mode, first.id),
                    None => continue,
                }
            };
            children.push(tree::Entry {
                mode,
                filename: name.to_owned(),
                oid: id,
            });
        }
        if children.is_empty() {
            return Ok(None);
        }
        let tree = Tree { entries: children };
        Ok(Some(self.local.write_object(&tree)?.detach()))
    }
}

#[cfg(test)]
mod tests;
