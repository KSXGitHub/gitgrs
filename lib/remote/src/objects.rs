//! Which objects one repository has and another lacks.

use crate::{RemoteResult, Session};
use gitgrs_git::Ends;
use gix::{
    ObjectId,
    hashtable::HashSet,
    objs::{CommitRefIter, Kind, TagRefIter, TreeRefIter, tree::EntryKind},
};

/// Objects to send, in the order to send them in.
#[derive(Debug, Default)]
pub(crate) struct Selection {
    commits: Vec<ObjectId>,
    tags: HashSet<ObjectId>,
    trees_and_blobs: Vec<ObjectId>,
}

impl Selection {
    pub(crate) fn len(&self) -> usize {
        [&self.commits, &self.trees_and_blobs]
            .into_iter()
            .map(Vec::len)
            .fold(self.tags.len(), usize::saturating_add)
    }

    pub(crate) fn add_tag(&mut self, tag: ObjectId) {
        self.tags.insert(tag);
    }

    pub(crate) fn commits(&self) -> &[ObjectId] {
        &self.commits
    }

    pub(crate) fn into_ids(self) -> impl Iterator<Item = ObjectId> {
        self.commits
            .into_iter()
            .chain(self.tags)
            .chain(self.trees_and_blobs)
    }
}

/// The repository as it is without the replacements below `refs/replace/`, which
/// another repository does not have.
pub(crate) fn without_replacements(repository: &gix::Repository) -> gix::Repository {
    let mut repository = repository.clone();
    repository.objects.ignore_replacements = true;
    repository
}

/// The objects that `wanted` needs and that a repository with everything that
/// `known` needs may lack. An id in `known` that is not here is ignored.
pub(crate) fn missing_objects(
    repository: &gix::Repository,
    wanted: &[ObjectId],
    known: &[ObjectId],
    session: &Session,
) -> RemoteResult<Selection> {
    let mut walk = Walk {
        repository: &without_replacements(repository),
        session,
        seen: HashSet::default(),
        selection: Selection::default(),
    };
    let known_commits = walk.mark_known(known)?;
    let wanted_commits = walk.add_wanted(wanted)?;
    walk.add_commits(wanted_commits, known_commits)?;
    Ok(walk.selection)
}

/// The object that a tag points at, through any other tags, and the tags on the
/// way.
pub(crate) fn peel(
    repository: &gix::Repository,
    id: ObjectId,
) -> RemoteResult<(Vec<ObjectId>, Kind, ObjectId)> {
    let mut tags = Vec::new();
    let mut id = id;
    loop {
        let object = repository.find_object(id)?;
        if object.kind != Kind::Tag {
            return Ok((tags, object.kind, id));
        }
        tags.push(id);
        id = TagRefIter::from_bytes(&object.data, repository.object_hash()).target_id()?;
    }
}

struct Walk<'a> {
    repository: &'a gix::Repository,
    session: &'a Session,
    seen: HashSet<ObjectId>,
    selection: Selection,
}

impl Walk<'_> {
    /// Mark what the other side has, and return its commits.
    fn mark_known(&mut self, known: &[ObjectId]) -> RemoteResult<Vec<ObjectId>> {
        let mut commits = Vec::new();
        for id in known {
            if !self.repository.has_object(id) {
                continue;
            }
            let (tags, kind, target) = peel(self.repository, *id)?;
            self.seen.extend(tags);
            match kind {
                Kind::Commit => commits.push(target),
                Kind::Tree => {
                    self.new_objects_of(target)?;
                }
                Kind::Blob | Kind::Tag => {
                    self.seen.insert(target);
                }
            }
        }
        Ok(commits)
    }

    /// Select what `wanted` names apart from commits, and return those.
    fn add_wanted(&mut self, wanted: &[ObjectId]) -> RemoteResult<Vec<ObjectId>> {
        let mut commits = Vec::new();
        for id in wanted {
            let (tags, kind, target) = peel(self.repository, *id)?;
            for tag in tags {
                if self.seen.insert(tag) {
                    self.selection.add_tag(tag);
                }
            }
            match kind {
                Kind::Commit => commits.push(target),
                Kind::Tree => self.add_tree(target)?,
                Kind::Blob | Kind::Tag => {
                    if self.seen.insert(target) {
                        self.selection.trees_and_blobs.push(target);
                    }
                }
            }
        }
        Ok(commits)
    }

    fn add_commits(&mut self, wanted: Vec<ObjectId>, known: Vec<ObjectId>) -> RemoteResult<()> {
        let ends = Ends {
            tips: wanted,
            hidden: known,
        };
        let mut commits = HashSet::<ObjectId>::default();
        let mut parents = HashSet::<ObjectId>::default();
        for info in ends.newest_first(self.repository)? {
            self.session.check_cancelled()?;
            let info = info?;
            commits.insert(info.id);
            parents.extend(info.parent_ids.iter().copied());
            self.selection.commits.push(info.id);
        }
        // The parents that were not selected are the last commits that the other
        // side has, and most of their files are in the selected ones as well.
        for boundary in parents.difference(&commits) {
            if self.repository.has_object(boundary) {
                let tree = self.tree_of(*boundary)?;
                self.new_objects_of(tree)?;
            }
        }
        for commit in self.selection.commits.clone() {
            let tree = self.tree_of(commit)?;
            self.add_tree(tree)?;
        }
        Ok(())
    }

    fn tree_of(&self, commit: ObjectId) -> RemoteResult<ObjectId> {
        let commit = self.repository.find_object(commit)?;
        let hash = self.repository.object_hash();
        Ok(CommitRefIter::from_bytes(&commit.data, hash).tree_id()?)
    }

    fn add_tree(&mut self, tree: ObjectId) -> RemoteResult<()> {
        let new = self.new_objects_of(tree)?;
        self.selection.trees_and_blobs.extend(new);
        Ok(())
    }

    /// The objects of a tree that were not seen before, which now are.
    fn new_objects_of(&mut self, root: ObjectId) -> RemoteResult<Vec<ObjectId>> {
        let mut new = Vec::new();
        let mut trees = Vec::new();
        if self.seen.insert(root) {
            new.push(root);
            trees.push(root);
        }
        while let Some(tree) = trees.pop() {
            self.session.check_cancelled()?;
            let tree = self.repository.find_object(tree)?;
            for entry in TreeRefIter::from_bytes(&tree.data, self.repository.object_hash()) {
                let entry = entry?;
                let id = entry.oid.to_owned();
                let kind = entry.mode.kind();
                // The commit of a submodule is in the submodule's repository.
                if kind == EntryKind::Commit || !self.seen.insert(id) {
                    continue;
                }
                new.push(id);
                if kind == EntryKind::Tree {
                    trees.push(id);
                }
            }
        }
        Ok(new)
    }
}

#[cfg(test)]
mod tests;
