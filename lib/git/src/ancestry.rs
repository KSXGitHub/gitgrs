//! Commits that lead to one another, read as leniently as git does: a history ends where that
//! of a shallow clone does, and a signature that git would not write like that is no error.

use crate::{
    CommitId, Divergence, GitResult,
    commit::{repaired, without_parents},
};
use gix::{
    ObjectId,
    hash::oid,
    objs::{Data, Find},
    revision::plumbing::{ahead_behind_counts, merge_base, merge_base::Flags},
    revwalk::{Graph, graph::Commit},
    traverse::commit::{Info, Simple, simple, topo},
};

/// The objects of a repository, for the walks of the library.
pub struct Commits<'repo> {
    local: &'repo gix::Repository,
    shallow: Option<gix::shallow::Commits>,
}

impl<'repo> Commits<'repo> {
    /// # Errors
    ///
    /// If it cannot be read where the history of a shallow clone ends.
    pub fn of(local: &'repo gix::Repository) -> GitResult<Self> {
        let shallow = local.shallow_commits()?;
        Ok(Self { local, shallow })
    }

    fn is_cut(&self, id: &oid) -> bool {
        let found = self.shallow.as_ref();
        let found = found.map(|commits| commits.binary_search(&id.to_owned()));
        matches!(found, Some(Ok(_)))
    }
}

impl Find for Commits<'_> {
    fn try_find<'a>(&self, id: &oid, buffer: &'a mut Vec<u8>) -> gix::Result<Option<Data<'a>>> {
        let Some(found) = self.local.objects.try_find(id, buffer)? else {
            return Ok(None);
        };
        let (kind, object_hash) = (found.kind, found.object_hash);
        if kind.is_commit() {
            if self.is_cut(id) {
                *buffer = without_parents(buffer);
            }
            if let Some(repaired) = repaired(buffer) {
                *buffer = repaired;
            }
        }
        Ok(Some(Data {
            kind,
            object_hash,
            data: buffer,
        }))
    }
}

/// Which commits a walk goes to: what the tips reach and the hidden commits do not.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Ends {
    pub tips: Vec<ObjectId>,
    pub hidden: Vec<ObjectId>,
}

impl Ends {
    /// Walk to the newest commit first. A commit can come before one of its children if a clock
    /// was wrong, but the first one comes at once.
    ///
    /// # Errors
    ///
    /// If a commit cannot be read.
    pub fn newest_first(
        self,
        local: &gix::Repository,
    ) -> GitResult<impl Iterator<Item = gix::Result<Info>>> {
        let newest_first = simple::CommitTimeOrder::NewestFirst;
        let walk = Simple::new(self.tips, Commits::of(local)?)
            .sorting(simple::Sorting::ByCommitTime(newest_first))?
            .commit_graph(local.commit_graph_if_enabled()?)
            .hide(self.hidden)?;
        Ok(walk)
    }

    /// Walk to every commit before its parents, which takes a look at all of them first.
    ///
    /// # Errors
    ///
    /// If a commit cannot be read.
    pub fn children_first(
        self,
        local: &gix::Repository,
        sorting: topo::Sorting,
    ) -> GitResult<impl Iterator<Item = gix::Result<Info>>> {
        let walk = topo::Builder::from_iters(Commits::of(local)?, self.tips, Some(self.hidden))
            .sorting(sorting)
            .with_commit_graph(local.commit_graph_if_enabled()?)
            .build()?;
        Ok(walk)
    }
}

/// The best common ancestors of two commits.
///
/// # Errors
///
/// If a commit cannot be read.
pub fn merge_bases(
    local: &gix::Repository,
    one: CommitId,
    other: CommitId,
) -> GitResult<Vec<CommitId>> {
    let bases = with_graph(local, |graph| {
        merge_base(one.object_id(), &[other.object_id()], graph)
    })?;
    let bases = bases.into_iter().flatten().map(CommitId::from);
    Ok(bases.collect())
}

/// How many commits each of two branches has that the other lacks.
pub(crate) fn divergence(
    local: &gix::Repository,
    branch: CommitId,
    upstream: CommitId,
) -> GitResult<Divergence> {
    let counts = with_graph(local, |graph| {
        ahead_behind_counts(branch.object_id(), upstream.object_id(), graph)
    })?;
    Ok(Divergence {
        ahead: counts.ahead,
        behind: counts.behind,
    })
}

fn with_graph<Answer>(
    local: &gix::Repository,
    ask: impl FnOnce(&mut Graph<'_, '_, Commit<Flags>>) -> gix::Result<Answer>,
) -> GitResult<Answer> {
    let commit_graph = local.commit_graph_if_enabled()?;
    let mut graph = Graph::new(Commits::of(local)?, commit_graph.as_ref());
    Ok(ask(&mut graph)?)
}

#[cfg(test)]
mod tests;
