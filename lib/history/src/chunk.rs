use gitgrs_git::{CommitId, CommitSummary};
use gitgrs_lanes::{Commit, Lanes, Node, Row};
use std::ops::Range;

/// How many rows a graph has to be worked out for to get to any one of them.
const CHECKPOINT_ROWS: usize = 256;

/// Rows that follow each other in the list.
#[derive(Clone, Debug)]
pub struct Chunk {
    commits: Vec<CommitSummary>,
    /// The rows, ordered by the id of their commit.
    by_id: Vec<u32>,
    nodes: Vec<RowNodes>,
    /// The lanes above every [`CHECKPOINT_ROWS`]th row.
    checkpoints: Vec<Lanes>,
}

/// What the graph needs to know about a commit.
#[derive(Clone, Debug)]
pub(crate) struct RowNodes {
    pub(crate) node: Node,
    pub(crate) parents: Vec<Node>,
    pub(crate) patience: Option<u32>,
    /// Whether the commit is a parent of one in the rows above.
    pub(crate) has_child: bool,
}

/// What the graph shows in a row.
#[derive(Debug, Eq, PartialEq)]
pub struct GraphRow {
    pub row: Row,
    /// Whether a line that ended in a row above would have reached this commit.
    pub is_resumed: bool,
}

impl RowNodes {
    fn place(&self, lanes: &mut Lanes) -> Row {
        lanes.place(Commit {
            node: self.node,
            parents: &self.parents,
            patience: self.patience,
        })
    }
}

impl Chunk {
    /// Make a chunk of rows that begin with `lanes`, which end up as those below it.
    pub(crate) fn new(
        commits: Vec<CommitSummary>,
        nodes: Vec<RowNodes>,
        lanes: &mut Lanes,
    ) -> Self {
        let mut checkpoints = Vec::new();
        for (index, row) in nodes.iter().enumerate() {
            if index.is_multiple_of(CHECKPOINT_ROWS) {
                checkpoints.push(lanes.clone());
            }
            row.place(lanes);
        }
        let id = |row: u32| commits.get(row as usize).map(|commit| commit.id);
        // A walk sends far fewer commits at a time than a `u32` can count.
        let mut by_id: Vec<_> = (0..commits.len() as u32).collect();
        by_id.sort_unstable_by_key(|row| id(*row));
        Self {
            commits,
            by_id,
            nodes,
            checkpoints,
        }
    }

    #[must_use]
    pub fn commits(&self) -> &[CommitSummary] {
        &self.commits
    }

    /// The row in this chunk that shows a commit.
    #[must_use]
    pub fn position(&self, id: CommitId) -> Option<usize> {
        let id_at = |row: &u32| self.commits.get(*row as usize).map(|commit| commit.id);
        let found = self.by_id.binary_search_by_key(&Some(id), id_at).ok()?;
        self.by_id.get(found).map(|row| *row as usize)
    }

    /// The graph of some rows of this chunk.
    pub(crate) fn graph(&self, rows: Range<usize>) -> Vec<GraphRow> {
        let checkpoint = rows.start.checked_div(CHECKPOINT_ROWS).unwrap_or_default();
        let Some(lanes) = self.checkpoints.get(checkpoint) else {
            return Vec::new();
        };
        let mut lanes = lanes.clone();
        let first = checkpoint.saturating_mul(CHECKPOINT_ROWS);
        let nodes = self.nodes.iter().take(rows.end).skip(first);
        let placed = nodes.map(|nodes| {
            let row = nodes.place(&mut lanes);
            GraphRow {
                is_resumed: row.is_tip && nodes.has_child,
                row,
            }
        });
        placed.skip(rows.start.saturating_sub(first)).collect()
    }
}
