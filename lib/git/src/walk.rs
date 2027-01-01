use crate::{
    CommitId, GitError, GitResult, Identity, Repository, Timestamp, commit::signature,
    encoding::decode,
};
use bstr::ByteSlice;
use gitgrs_worker::Cancel;
use gix::{revision::walk::Sorting, traverse::commit::simple::CommitTimeOrder};
use std::{
    collections::HashSet,
    mem,
    sync::Arc,
    time::{Duration, Instant},
};

/// Enough commits to fill a window, which are worth showing at once.
const FIRST_BATCH: usize = 128;
const LARGEST_BATCH: usize = 4096;
/// How long a batch may take to fill.
const BATCH_TIME: Duration = Duration::from_millis(100);

/// What a list of commits says about one of them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommitSummary {
    pub id: CommitId,
    pub parents: Vec<CommitId>,
    pub subject: Box<str>,
    pub author: Arc<Identity>,
    pub authored: Timestamp,
    pub committer: Arc<Identity>,
    pub committed: Timestamp,
}

/// How commits that are not related are ordered. A commit is always before its parents.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WalkOrder {
    /// The newest first.
    #[default]
    Time,
    /// Branch by branch.
    Topology,
}

/// Which commits to list: what the tips reach and the hidden commits do not.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WalkRequest {
    pub tips: Vec<CommitId>,
    pub hidden: Vec<CommitId>,
    pub order: WalkOrder,
}

/// What a walk has to say while it is under way.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WalkEvent {
    /// The next commits of the list.
    Commits(Vec<CommitSummary>),
    /// The commits so far were in the wrong order, and the list starts again.
    Restarted,
}

impl Repository {
    /// List the commits of `request` in batches, the first of them as soon as it fills a
    /// window.
    ///
    /// # Errors
    ///
    /// If a commit cannot be read, the job is cancelled or `emit` fails.
    pub fn walk(
        &self,
        request: &WalkRequest,
        cancel: &Cancel,
        mut emit: impl FnMut(WalkEvent) -> GitResult<()>,
    ) -> GitResult<()> {
        let mut walker = Walker {
            repository: self.local(),
            request,
            cancel,
            identities: HashSet::new(),
        };
        let sorting = match request.order {
            WalkOrder::Topology => Sorting::TopoOrder,
            // This one order needs no look at the whole history before the first commit. It
            // goes wrong where a clock did.
            WalkOrder::Time => {
                let newest_first = Sorting::ByCommitTime(CommitTimeOrder::NewestFirst);
                match walker.list(newest_first, &mut emit)? {
                    Listing::Complete => return Ok(()),
                    Listing::OutOfOrder => {}
                }
                emit(WalkEvent::Restarted)?;
                Sorting::DateOrder
            }
        };
        walker.list(sorting, &mut emit)?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Listing {
    Complete,
    /// A commit came after one of its parents.
    OutOfOrder,
}

struct Walker<'request> {
    repository: gix::Repository,
    request: &'request WalkRequest,
    cancel: &'request Cancel,
    /// Most histories are the work of few people.
    identities: HashSet<Arc<Identity>>,
}

impl Walker<'_> {
    fn list(
        &mut self,
        sorting: Sorting,
        emit: &mut impl FnMut(WalkEvent) -> GitResult<()>,
    ) -> GitResult<Listing> {
        let repository = self.repository.clone();
        let ids = |commits: &[CommitId]| {
            let ids = commits.iter().map(|commit| commit.object_id());
            ids.collect::<Vec<_>>()
        };
        let walk = repository
            .rev_walk(ids(&self.request.tips))
            .with_hidden(ids(&self.request.hidden))
            .sorting(sorting)
            .all()?;
        let mut listed = gix::hashtable::HashSet::default();
        let mut batch = Batch::default();
        for commit in walk {
            if self.cancel.is_cancelled() {
                return Err(GitError::Cancelled);
            }
            let commit = match commit {
                Ok(commit) => self.summary(&commit),
                Err(error) => Err(error.into()),
            };
            let commit = match commit {
                Ok(commit) => commit,
                Err(error) => {
                    batch.flush(emit)?;
                    return Err(error);
                }
            };
            if commit
                .parents
                .iter()
                .any(|parent| listed.contains(&parent.object_id()))
            {
                return Ok(Listing::OutOfOrder);
            }
            listed.insert(commit.id.object_id());
            batch.push(commit, emit)?;
        }
        batch.flush(emit)?;
        Ok(Listing::Complete)
    }

    fn summary(&mut self, info: &gix::revision::walk::Info<'_>) -> GitResult<CommitSummary> {
        let object = info.object()?;
        let commit = object.decode()?;
        let subject = commit.message.trim_start_with(|byte| byte == '\n');
        let subject = subject.lines().next().unwrap_or_default();
        let author = signature(commit.author(), commit.encoding);
        let committer = signature(commit.committer(), commit.encoding);
        Ok(CommitSummary {
            id: info.id.into(),
            // Those of the walk, because a shallow clone lacks the ones the commit names.
            parents: info
                .parent_ids
                .iter()
                .copied()
                .map(CommitId::from)
                .collect(),
            subject: decode(subject, commit.encoding).into(),
            author: self.intern(author.identity),
            authored: author.timestamp,
            committer: self.intern(committer.identity),
            committed: committer.timestamp,
        })
    }

    fn intern(&mut self, identity: Identity) -> Arc<Identity> {
        if let Some(known) = self.identities.get(&identity) {
            return Arc::clone(known);
        }
        let identity = Arc::new(identity);
        self.identities.insert(Arc::clone(&identity));
        identity
    }
}

/// Commits on their way to the list.
struct Batch {
    commits: Vec<CommitSummary>,
    capacity: usize,
    started: Instant,
}

impl Default for Batch {
    fn default() -> Self {
        Self {
            commits: Vec::new(),
            capacity: FIRST_BATCH,
            started: Instant::now(),
        }
    }
}

impl Batch {
    fn push(
        &mut self,
        commit: CommitSummary,
        emit: &mut impl FnMut(WalkEvent) -> GitResult<()>,
    ) -> GitResult<()> {
        self.commits.push(commit);
        if self.commits.len() >= self.capacity || self.started.elapsed() >= BATCH_TIME {
            self.flush(emit)?;
        }
        Ok(())
    }

    fn flush(&mut self, emit: &mut impl FnMut(WalkEvent) -> GitResult<()>) -> GitResult<()> {
        if !self.commits.is_empty() {
            emit(WalkEvent::Commits(mem::take(&mut self.commits)))?;
        }
        self.capacity = LARGEST_BATCH;
        self.started = Instant::now();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
