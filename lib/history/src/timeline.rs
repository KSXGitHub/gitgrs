use crate::Chunk;
use gitgrs_git::{CommitId, CommitSummary};
use gitgrs_lanes::Row;
use std::{ops::Range, sync::Arc};

/// As much of the list of commits as has been loaded.
#[derive(Clone, Debug, Default)]
pub struct History {
    chunks: Vec<Arc<Chunk>>,
    /// The row after each chunk.
    ends: Vec<usize>,
}

impl History {
    pub fn push(&mut self, chunk: Arc<Chunk>) {
        let end = self.row_count().saturating_add(chunk.commits().len());
        self.ends.push(end);
        self.chunks.push(chunk);
    }

    #[must_use]
    pub fn row_count(&self) -> usize {
        self.ends.last().copied().unwrap_or_default()
    }

    #[must_use]
    pub fn chunks(&self) -> &[Arc<Chunk>] {
        &self.chunks
    }

    #[must_use]
    pub fn commit(&self, row: usize) -> Option<&CommitSummary> {
        let index = self.chunk_at(row);
        let first = self.first_row(index);
        let chunk = self.chunks.get(index)?;
        chunk.commits().get(row.checked_sub(first)?)
    }

    /// The row that shows a commit.
    #[must_use]
    pub fn position(&self, id: CommitId) -> Option<usize> {
        let chunks = self.chunks.iter().enumerate();
        chunks.into_iter().find_map(|(index, chunk)| {
            let row = chunk.position(id)?;
            row.checked_add(self.first_row(index))
        })
    }

    /// The graph of some rows.
    #[must_use]
    pub fn graph(&self, rows: Range<usize>) -> Vec<Row> {
        let mut graph = Vec::with_capacity(rows.len());
        let first_chunk = self.chunk_at(rows.start);
        for (index, chunk) in self.chunks.iter().enumerate().skip(first_chunk) {
            let first = self.first_row(index);
            if rows.end <= first {
                break;
            }
            let end = chunk.commits().len().min(rows.end.saturating_sub(first));
            graph.extend(chunk.graph(rows.start.saturating_sub(first)..end));
        }
        graph
    }

    /// The first row of a chunk.
    #[must_use]
    pub fn first_row(&self, chunk: usize) -> usize {
        let previous = chunk.checked_sub(1);
        previous
            .and_then(|previous| self.ends.get(previous))
            .copied()
            .unwrap_or_default()
    }

    fn chunk_at(&self, row: usize) -> usize {
        self.ends.partition_point(|end| *end <= row)
    }
}

#[cfg(test)]
mod tests;
