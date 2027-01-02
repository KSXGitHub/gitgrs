//! Whether a commit is among the ancestors of another.

use crate::{RemoteError, RemoteResult, Session};
use gitgrs_git::Commits;
use gix::{
    Error, ObjectId, Repository, Result, commitgraph,
    objs::{Data, Find},
    oid,
    revision::plumbing::{merge_base, merge_base::Flags},
    revwalk::{Graph, graph::Commit},
};

#[cfg(test)]
mod tests;

/// Answers questions about commits that share a history, and reads each commit once for all
/// of them.
pub(crate) struct Ancestry<'a> {
    graph: Graph<'a, 'a, Commit<Flags>>,
    session: &'a Session,
}

impl<'a> Ancestry<'a> {
    pub(crate) fn new(
        repository: &'a Repository,
        commit_graph: Option<&'a commitgraph::Graph>,
        session: &'a Session,
    ) -> RemoteResult<Self> {
        let commits = Commits::of(repository)?;
        Ok(Self::over(commits, commit_graph, session))
    }

    fn over(
        objects: impl Find + 'a,
        commit_graph: Option<&'a commitgraph::Graph>,
        session: &'a Session,
    ) -> Self {
        let objects = UntilCancelled { objects, session };
        Self {
            graph: Graph::new(objects, commit_graph),
            session,
        }
    }

    /// Whether `ancestor` can be reached from `descendant`, or is the same commit. The answer
    /// does not rely on the dates of the commits, as the clock of whoever made one can be wrong.
    pub(crate) fn is_ancestor(
        &mut self,
        ancestor: ObjectId,
        descendant: ObjectId,
    ) -> RemoteResult<bool> {
        let bases = merge_base(ancestor, &[descendant], &mut self.graph);
        self.session.check_cancelled()?;
        Ok(bases?.is_some_and(|bases| bases.iter().any(|base| *base == ancestor)))
    }
}

/// The file in which git keeps the parents of commits, which are quicker to read there. Without
/// it, or if it is damaged, they are read from the commits.
pub(crate) fn commit_graph(repository: &Repository) -> Option<commitgraph::Graph> {
    repository.commit_graph_if_enabled().ok().flatten()
}

/// Objects that cannot be read after a cancellation. This ends a walk of the library, which
/// does not look for one.
struct UntilCancelled<'a, Objects> {
    objects: Objects,
    session: &'a Session,
}

impl<Objects: Find> Find for UntilCancelled<'_, Objects> {
    fn try_find<'a>(&self, id: &oid, buffer: &'a mut Vec<u8>) -> Result<Option<Data<'a>>> {
        if self.session.cancel.is_cancelled() {
            return Err(Error::from_error(RemoteError::Cancelled));
        }
        self.objects.try_find(id, buffer)
    }
}
