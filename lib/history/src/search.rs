use crate::Chunk;
use gitgrs_git::{CommitReader, CommitSummary, GitError, GitResult, Identity, Repository};
use gitgrs_text::Needle;
use gitgrs_worker::Cancel;
use std::{num::NonZeroUsize, sync::Arc, thread};

/// Fewer digits than this are more likely to be a word.
const SHORTEST_ID: usize = 4;

/// What to look for in commits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchQuery {
    needle: Needle,
    /// The text, if a commit's id can begin with it.
    id: Option<String>,
}

impl SearchQuery {
    /// `None` if the text is blank.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim();
        let is_id = text.len() >= SHORTEST_ID && text.bytes().all(|byte| byte.is_ascii_hexdigit());
        Some(Self {
            needle: Needle::new(text)?,
            id: is_id.then(|| text.to_ascii_lowercase()),
        })
    }

    fn is_in_summary(&self, commit: &CommitSummary) -> bool {
        let is_in_identity = |identity: &Identity| self.needle.is_in(&identity.to_string());
        let has_id = |id: &String| commit.id.to_string().starts_with(id);
        self.id.as_ref().is_some_and(has_id)
            || self.needle.is_in(&commit.subject)
            || is_in_identity(&commit.author)
            || (commit.committer != commit.author && is_in_identity(&commit.committer))
    }

    fn is_in_commit(&self, commit: &CommitSummary, reader: &CommitReader) -> GitResult<bool> {
        if self.is_in_summary(commit) {
            return Ok(true);
        }
        let body = reader.read(commit.id)?.message.body;
        Ok(self.needle.is_in(&body))
    }

    /// The rows of a chunk that match.
    fn rows_in(
        &self,
        chunk: &Chunk,
        repository: &Repository,
        cancel: &Cancel,
    ) -> GitResult<Vec<usize>> {
        let reader = repository.commit_reader();
        let mut rows = Vec::new();
        for (row, commit) in chunk.commits().iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(GitError::Cancelled);
            }
            if self.is_in_commit(commit, &reader)? {
                rows.push(row);
            }
        }
        Ok(rows)
    }
}

/// Look through `chunks` and send the matching rows of each, in order. A row counts from the
/// start of its chunk.
///
/// # Errors
///
/// If a commit cannot be read or the job is cancelled.
pub fn search(
    repository: &Repository,
    chunks: &[Arc<Chunk>],
    query: &SearchQuery,
    cancel: &Cancel,
    mut emit: impl FnMut(Vec<usize>),
) -> GitResult<()> {
    let threads = thread::available_parallelism()
        .map(NonZeroUsize::get)
        .unwrap_or(1);
    let mut rest = chunks;
    while !rest.is_empty() {
        let (group, after) = rest.split_at_checked(threads).unwrap_or((rest, &[]));
        rest = after;
        for rows in search_group(repository, group, query, cancel) {
            emit(rows?);
        }
    }
    Ok(())
}

/// Look through a few chunks at the same time.
fn search_group<'chunks>(
    repository: &Repository,
    chunks: &'chunks [Arc<Chunk>],
    query: &SearchQuery,
    cancel: &Cancel,
) -> Vec<GitResult<Vec<usize>>> {
    thread::scope(|scope| {
        let spawn = |chunk: &'chunks Arc<Chunk>| {
            let job = move || query.rows_in(chunk, repository, cancel);
            (chunk, thread::Builder::new().spawn_scoped(scope, job))
        };
        let threads: Vec<_> = chunks.iter().map(spawn).collect();
        let join = |(chunk, thread): (&Arc<Chunk>, Result<thread::ScopedJoinHandle<'_, _>, _>)| {
            let joined = thread.ok().and_then(|thread| thread.join().ok());
            joined.unwrap_or_else(|| query.rows_in(chunk, repository, cancel))
        };
        threads.into_iter().map(join).collect()
    })
}

#[cfg(test)]
mod tests;
