use crate::Chunk;
use gitgrs_git::{CommitReader, CommitSummary, GitError, GitResult, Identity, Repository};
use gitgrs_text::Needle;
use gitgrs_worker::Cancel;
use std::{num::NonZeroUsize, sync::Arc, thread};

/// Fewer digits than this are more likely to be a word.
const SHORTEST_ID: usize = 4;

/// What a search finds in one chunk.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Matches {
    /// The rows that match, which count from the start of the chunk.
    pub rows: Vec<usize>,
    /// How many commits could match by a message that cannot be read.
    pub unreadable: usize,
}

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

    /// Where the first match in a text ends.
    #[must_use]
    pub fn end_in(&self, text: &str) -> Option<usize> {
        self.needle.end_in(text)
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

    fn matches_in(
        &self,
        chunk: &Chunk,
        repository: &Repository,
        cancel: &Cancel,
    ) -> GitResult<Matches> {
        let reader = repository.commit_reader();
        let mut matches = Matches::default();
        for (row, commit) in chunk.commits().iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(GitError::Cancelled);
            }
            match self.is_in_commit(commit, &reader) {
                Ok(true) => matches.rows.push(row),
                Ok(false) => {}
                Err(_) => matches.unreadable = matches.unreadable.saturating_add(1),
            }
        }
        Ok(matches)
    }
}

/// Look through `chunks` and send what matches in each, in order.
///
/// # Errors
///
/// If the job is cancelled.
pub fn search(
    repository: &Repository,
    chunks: &[Arc<Chunk>],
    query: &SearchQuery,
    cancel: &Cancel,
    mut emit: impl FnMut(Matches),
) -> GitResult<()> {
    let threads = thread::available_parallelism()
        .map(NonZeroUsize::get)
        .unwrap_or(1);
    let mut rest = chunks;
    while !rest.is_empty() {
        let (group, after) = rest.split_at_checked(threads).unwrap_or((rest, &[]));
        rest = after;
        for matches in search_group(repository, group, query, cancel) {
            emit(matches?);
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
) -> Vec<GitResult<Matches>> {
    thread::scope(|scope| {
        let spawn = |chunk: &'chunks Arc<Chunk>| {
            let job = move || query.matches_in(chunk, repository, cancel);
            (chunk, thread::Builder::new().spawn_scoped(scope, job))
        };
        let threads: Vec<_> = chunks.iter().map(spawn).collect();
        let join = |(chunk, thread): (&Arc<Chunk>, Result<thread::ScopedJoinHandle<'_, _>, _>)| {
            let joined = thread.ok().and_then(|thread| thread.join().ok());
            joined.unwrap_or_else(|| query.matches_in(chunk, repository, cancel))
        };
        threads.into_iter().map(join).collect()
    })
}

#[cfg(test)]
mod tests;
