use crate::{Chunk, CommitFilter, chunk::RowNodes, filter::Sieve};
use gitgrs_git::{
    CommitId, CommitSummary, GitError, GitResult, Repository, WalkEvent, WalkRequest,
};
use gitgrs_lanes::{Lanes, Node};
use gitgrs_worker::Cancel;
use gix::{ObjectId, hashtable::HashMap};
use std::{collections::HashSet, sync::Arc};

/// A list of commits to load.
#[derive(Clone, Debug, Default)]
pub struct HistoryRequest {
    pub walk: WalkRequest,
    pub filter: CommitFilter,
    /// Tips whose history gets the leftmost lanes, in this order. One that the walk does not
    /// start from gets none.
    pub mainline: Vec<CommitId>,
    /// For how many rows a line goes on towards a commit that has not come yet. Without a
    /// number it always does.
    pub patience: Option<u32>,
}

#[derive(Clone, Debug)]
pub enum HistoryEvent {
    Chunk(Arc<Chunk>),
    /// How many commits have been looked at, whether or not the filter kept them.
    Examined(usize),
    /// The rows so far were in the wrong order, and the list starts again.
    Restarted,
}

/// Load a list of commits from its first row on.
///
/// # Errors
///
/// If something cannot be read or the job is cancelled. What was sent before remains valid.
pub fn load(
    repository: &Repository,
    request: &HistoryRequest,
    cancel: &Cancel,
    mut emit: impl FnMut(HistoryEvent),
) -> GitResult<()> {
    let mut loader = Loader::new(repository, request);
    repository.walk(&request.walk, cancel, |event| {
        match event {
            WalkEvent::Restarted => {
                loader = Loader::new(repository, request);
                emit(HistoryEvent::Restarted);
            }
            WalkEvent::Commits(commits) => {
                loader.examined = loader.examined.saturating_add(commits.len());
                let chunk = loader.add(commits, cancel)?;
                chunk
                    .into_iter()
                    .map(HistoryEvent::Chunk)
                    .for_each(&mut emit);
                emit(HistoryEvent::Examined(loader.examined));
            }
        }
        Ok(())
    })
}

struct Loader<'request> {
    request: &'request HistoryRequest,
    sieve: Sieve<'request>,
    nodes: Nodes,
    lanes: Lanes,
    examined: usize,
}

/// A number for each commit, in the order in which they are named.
#[derive(Default)]
struct Nodes {
    numbers: HashMap<ObjectId, u32>,
    /// The parents that have not had their own row yet.
    parents: HashSet<u32>,
}

impl Nodes {
    fn get(&mut self, commit: CommitId) -> Node {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a history of so many commits does not fit in memory"
        )]
        let next = self.numbers.len() as u32;
        Node(*self.numbers.entry(commit.object_id()).or_insert(next))
    }
}

impl<'request> Loader<'request> {
    fn new(repository: &Repository, request: &'request HistoryRequest) -> Self {
        let mut nodes = Nodes::default();
        let mut lanes = Lanes::default();
        if !request.filter.is_active() {
            let tips = &request.walk.tips;
            for tip in request.mainline.iter().filter(|tip| tips.contains(tip)) {
                lanes.reserve(nodes.get(*tip));
            }
        }
        Self {
            request,
            sieve: Sieve::new(repository, &request.filter),
            nodes,
            lanes,
            examined: 0,
        }
    }

    fn add(
        &mut self,
        commits: Vec<CommitSummary>,
        cancel: &Cancel,
    ) -> GitResult<Option<Arc<Chunk>>> {
        let has_gaps = self.request.filter.is_active();
        let mut kept = Vec::with_capacity(commits.len());
        for commit in commits {
            if cancel.is_cancelled() {
                return Err(GitError::Cancelled);
            }
            if !has_gaps || self.sieve.keeps(&commit)? {
                kept.push(commit);
            }
        }
        if kept.is_empty() {
            return Ok(None);
        }
        let nodes = kept.iter().map(|commit| self.row_nodes(commit, has_gaps));
        let nodes = nodes.collect();
        Ok(Some(Arc::new(Chunk::new(kept, nodes, &mut self.lanes))))
    }

    /// Lines would lead nowhere in a list with gaps, so there are none.
    fn row_nodes(&mut self, commit: &CommitSummary, has_gaps: bool) -> RowNodes {
        let parents = if has_gaps {
            &[]
        } else {
            commit.parents.as_slice()
        };
        let node = self.nodes.get(commit.id);
        let parents: Vec<_> = parents
            .iter()
            .map(|parent| self.nodes.get(*parent))
            .collect();
        self.nodes
            .parents
            .extend(parents.iter().map(|parent| parent.0));
        RowNodes {
            node,
            // No commit comes after its parent, so nobody asks for this one again.
            has_child: self.nodes.parents.remove(&node.0),
            parents,
            patience: self.request.patience,
        }
    }
}

#[cfg(test)]
mod tests;
