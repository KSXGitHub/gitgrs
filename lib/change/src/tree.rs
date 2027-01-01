//! Trees: writing the one that an index describes, and looking a file up.

use crate::{ChangeResult, content::Content, index::refuse_unresolved};
use bstr::{BStr, ByteSlice};
use gitgrs_git::{RepoPath, TreeId};
use gix::{
    ObjectId,
    index::{Entry, State, entry::Flags},
    objs::{
        Tree,
        tree::{self, EntryKind},
    },
};

/// Store what the index holds as a tree, and return its id.
pub(crate) fn write_tree(local: &gix::Repository, index: &State) -> ChangeResult<TreeId> {
    refuse_unresolved(index)?;
    let writer = Writer { local, index };
    Ok(match writer.directory(index.entries(), 0)? {
        Some(id) => id.into(),
        None => local.write_object(Tree::empty())?.detach().into(),
    })
}

/// What a tree holds at a path, unless it is a directory.
pub(crate) fn entry_at(
    local: &gix::Repository,
    tree: TreeId,
    path: &RepoPath,
) -> ChangeResult<Option<Content>> {
    let tree = local.find_tree(tree.object_id())?;
    let entry = tree.lookup_entry_by_path(path.as_path())?;
    Ok(entry
        .filter(|entry| !entry.mode().is_tree())
        .map(|entry| Content::of_tree_entry(entry.mode(), entry.object_id())))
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
