use crate::{
    CommitId, GitError, GitResult, Identity, Repository, Timestamp,
    ancestry::Ends,
    commit::{find_commit, signature, split_message},
    encoding::decode,
};
use bstr::ByteSlice;
use gitgrs_worker::Cancel;
use gix::traverse::commit::{Info, topo};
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
/// Enough for the commits that a walk reads twice. Eight times as much was no faster with
/// git.git, with a million commits or with 50,000 branches.
const OBJECT_CACHE_BYTES: usize = 2 << 20;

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

impl WalkRequest {
    fn ends(&self) -> Ends {
        let ids = |commits: &[CommitId]| {
            let ids = commits.iter().map(|commit| commit.object_id());
            ids.collect()
        };
        Ends {
            tips: ids(&self.tips),
            hidden: ids(&self.hidden),
        }
    }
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
        let mut local = self.local();
        local.object_cache_size(OBJECT_CACHE_BYTES);
        let mut walker = Walker {
            local: local.clone(),
            cancel,
            identities: Identities::default(),
        };
        let sorting = match request.order {
            WalkOrder::Topology => topo::Sorting::TopoOrder,
            // This one order needs no look at the whole history before the first commit. It
            // goes wrong where a clock did.
            WalkOrder::Time => {
                let walk = request.ends().newest_first(&local)?;
                match walker.list(walk, &mut emit)? {
                    Listing::Complete => return Ok(()),
                    Listing::OutOfOrder => {}
                }
                emit(WalkEvent::Restarted)?;
                topo::Sorting::DateOrder
            }
        };
        let walk = request.ends().children_first(&local, sorting)?;
        walker.list(walk, &mut emit)?;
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
    local: gix::Repository,
    cancel: &'request Cancel,
    identities: Identities,
}

/// The people of a history, each of them once, as most histories are the work of few.
#[derive(Default)]
struct Identities(HashSet<Arc<Identity>>);

impl Identities {
    fn intern(&mut self, identity: Identity) -> Arc<Identity> {
        if let Some(known) = self.0.get(&identity) {
            return Arc::clone(known);
        }
        let identity = Arc::new(identity);
        self.0.insert(Arc::clone(&identity));
        identity
    }
}

impl Walker<'_> {
    fn list(
        &mut self,
        walk: impl Iterator<Item = gix::Result<Info>>,
        emit: &mut impl FnMut(WalkEvent) -> GitResult<()>,
    ) -> GitResult<Listing> {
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

    fn summary(&mut self, info: &Info) -> GitResult<CommitSummary> {
        let id = CommitId::from(info.id);
        let commit = find_commit(&self.local, id)?;
        let commit = commit.decode()?;
        let (subject, _) = split_message(commit.message);
        let author = signature(commit.author(), commit.encoding);
        let committer = signature(commit.committer(), commit.encoding);
        Ok(CommitSummary {
            id,
            // Those of the walk, because a shallow clone lacks the ones the commit names.
            parents: info
                .parent_ids
                .iter()
                .copied()
                .map(CommitId::from)
                .collect(),
            subject: decode(subject.as_bstr(), commit.encoding).into(),
            author: self.identities.intern(author.identity),
            authored: author.timestamp,
            committer: self.identities.intern(committer.identity),
            committed: committer.timestamp,
        })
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
