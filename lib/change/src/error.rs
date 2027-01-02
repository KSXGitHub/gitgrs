use crate::{BranchUse, HookFailure};
use derive_more::{Display, Error, From};
use gitgrs_git::{
    BranchName, CommitId, GitError, InvalidName, MissingIdentity, RefName, RemoteName, RepoPath,
    TagName,
};
use gitgrs_text::spell_controls;
use std::{
    fmt, io,
    path::{Path, PathBuf},
};

/// Why an operation left the repository as it was, unless it is [`Self::Uncommitted`].
#[derive(Debug, Display, Error, From)]
#[non_exhaustive]
pub enum ChangeError {
    #[from]
    Git(GitError),
    #[display("cancelled")]
    Cancelled,
    #[display("{}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
    #[from]
    Collisions(Collisions),
    #[from]
    InvalidName(InvalidName),
    #[from]
    MissingIdentity(MissingIdentity),
    #[display("another program is changing the index; if none is running, delete {}", _0.display())]
    #[error(ignore)]
    IndexLocked(PathBuf),
    #[display("another program is changing the configuration; if none is running, delete {}", _0.display())]
    #[error(ignore)]
    ConfigLocked(PathBuf),
    #[display("the index is a sparse index, which is not supported")]
    SparseIndex,
    #[display("conflicts have to be resolved first: {}", Listing(_0))]
    #[error(ignore)]
    Unresolved(Vec<RepoPath>),
    #[display("the index already holds changes to commit: {}", Listing(_0))]
    #[error(ignore)]
    StagedChanges(Vec<RepoPath>),
    #[display("another program changed {_0} in the meantime")]
    #[error(ignore)]
    RefMoved(RefName),
    #[display(
        "another program changed what is checked out in the meantime: it is {} but was {}",
        Checkout(*found),
        Checkout(*expected)
    )]
    HeadMoved {
        expected: Option<CommitId>,
        found: Option<CommitId>,
    },
    #[display("another program changed what is staged in the meantime")]
    IndexMoved,
    #[display("the file {_0} changed in the meantime")]
    #[error(ignore)]
    ContentMoved(RepoPath),
    #[display("the path {_0} is no file that git can hold")]
    #[error(ignore)]
    Untrackable(RepoPath),
    #[display("the index holds no content for {_0}")]
    #[error(ignore)]
    NothingStaged(RepoPath),
    #[display("git tracks {_0}")]
    #[error(ignore)]
    Tracked(RepoPath),
    #[display("the path {_0} is a submodule, whose files belong to another repository")]
    #[error(ignore)]
    Submodule(RepoPath),
    #[display("the path {_0} is a repository of its own")]
    #[error(ignore)]
    NestedRepository(RepoPath),
    #[display("git does not allow the path {_0}")]
    #[error(ignore)]
    ForbiddenPath(RepoPath),
    #[display("git uses {_0} for something else than a branch")]
    #[error(ignore)]
    ReservedName(BranchName),
    #[display("there is already a branch {_0}")]
    #[error(ignore)]
    BranchExists(BranchName),
    #[display("there is no branch {_0}")]
    #[error(ignore)]
    NoSuchBranch(BranchName),
    #[display("the branch {branch} is {by} in {}", work_dir.display())]
    #[error(ignore)]
    BranchInUse {
        branch: BranchName,
        by: BranchUse,
        work_dir: PathBuf,
    },
    #[display("there is already a tag {_0}")]
    #[error(ignore)]
    TagExists(TagName),
    #[display("there is no tag {_0}")]
    #[error(ignore)]
    NoSuchTag(TagName),
    #[display("{wanted} cannot exist next to {existing}")]
    RefInTheWay { wanted: RefName, existing: RefName },
    #[display("there is already a remote {_0}")]
    #[error(ignore)]
    RemoteExists(RemoteName),
    #[display("there is no remote {_0}")]
    #[error(ignore)]
    NoSuchRemote(RemoteName),
    #[display("no remote is configured to fetch {_0}")]
    #[error(ignore)]
    NotTracked(RefName),
    #[display("a remote needs a URL")]
    EmptyUrl,
    #[display("the remote {_0} has several URLs; delete all but one from the configuration first")]
    #[error(ignore)]
    SeveralUrls(RemoteName),
    #[display("{_0} is no configuration key")]
    #[error(ignore)]
    InvalidKey(String),
    #[display("there is no commit yet")]
    NoCommitYet,
    #[display("there is nothing to commit")]
    NothingToCommit,
    #[display("the commit message is empty")]
    EmptyMessage,
    #[display("the commit message cannot be written in {_0}")]
    #[error(ignore)]
    Encoding(String),
    #[display("{_0} is a merge, which has more than one parent to compare with")]
    #[error(ignore)]
    MergeCommit(CommitId),
    #[display("the two branches have no commit in common")]
    Unrelated,
    #[display("{_0} is part of a series that git has to end")]
    #[error(ignore)]
    Series(Unfinished),
    #[display("{_0} has to be finished or aborted first")]
    #[error(ignore)]
    Unfinished(Unfinished),
    #[display("no operation is in progress")]
    NothingToAbort,
    #[display("there are no local changes to stash")]
    NothingToStash,
    #[display("there is no stash {_0}")]
    #[error(ignore)]
    NoSuchStash(usize),
    #[from]
    Hook(HookFailure),
    #[display("the commit could not be signed: {_0}")]
    #[error(ignore)]
    Signing(String),
    #[display("{cause}; {}", UnrestoredListing(unrestored))]
    Unrestored {
        #[error(source)]
        cause: Box<Self>,
        unrestored: Vec<Unrestored>,
    },
    /// The operation is in the index and in the working directory, and waits for a commit.
    #[display("{cause}\n\nEverything is staged, and {operation} has to be committed or aborted.")]
    Uncommitted {
        #[error(source)]
        cause: Box<Self>,
        operation: Unfinished,
    },
    #[display("{cause}; the stash was kept, and has all of the changes")]
    StashKept {
        #[error(source)]
        cause: Box<Self>,
    },
}

pub type ChangeResult<Value> = Result<Value, ChangeError>;

impl From<gix::Error> for ChangeError {
    fn from(error: gix::Error) -> Self {
        Self::Git(error.into())
    }
}

impl ChangeError {
    /// For `map_err` on a file operation.
    pub(crate) fn file(path: impl AsRef<Path>) -> impl FnOnce(io::Error) -> Self {
        move |source| Self::File {
            path: path.as_ref().to_owned(),
            source,
        }
    }

    /// Whether this says only that somebody cancelled the operation. If it could not take
    /// everything back, it says more than that.
    #[must_use]
    pub fn is_cancellation(&self) -> bool {
        matches!(self, Self::Cancelled | Self::Git(GitError::Cancelled))
    }

    /// Say as well what the failed operation could not take back.
    pub(crate) fn with_unrestored(self, unrestored: Vec<Unrestored>) -> Self {
        if unrestored.is_empty() {
            return self;
        }
        Self::Unrestored {
            cause: Box::new(self),
            unrestored,
        }
    }
}

/// What a failed operation changed and could not take back.
#[derive(Debug, Error)]
pub struct Unrestored {
    pub path: PathBuf,
    /// Where the old file is now, if its content may be nowhere else.
    pub kept_as: Option<PathBuf>,
    pub source: Box<ChangeError>,
}

impl fmt::Display for Unrestored {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            path,
            kept_as,
            source,
        } = self;
        let shown = |path: &Path| spell_controls(&path.to_string_lossy()).into_owned();
        write!(formatter, "{} could not be restored", shown(path))?;
        if let Some(kept_as) = kept_as {
            write!(formatter, " and is kept as {}", shown(kept_as))?;
        }
        write!(formatter, ": {source}")
    }
}

/// An operation that stopped at conflicts and waits for the user.
#[derive(Clone, Copy, Debug, Display, Eq, PartialEq)]
pub enum Unfinished {
    #[display("the merge in progress")]
    Merge,
    #[display("the cherry-pick in progress")]
    CherryPick,
    #[display("the revert in progress")]
    Revert,
    #[display("the rebase in progress")]
    Rebase,
    #[display("the series of patches being applied")]
    Patches,
    #[display("the bisection in progress")]
    Bisection,
}

/// Local changes that an operation would have lost.
#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub struct Collisions {
    /// In the order of the paths.
    pub collisions: Vec<Collision>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Collision {
    pub path: RepoPath,
    pub change: LocalChange,
}

/// What the user would have lost at a path.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum LocalChange {
    /// The index differs from the commit that is checked out.
    Staged,
    /// The file differs from the index.
    Unstaged,
    /// The index does not know the file, and no rule ignores it.
    Untracked,
}

impl fmt::Display for Collisions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let of_kind = |untracked: bool| -> Vec<RepoPath> {
            self.collisions
                .iter()
                .filter(|collision| (collision.change == LocalChange::Untracked) == untracked)
                .map(|collision| collision.path.clone())
                .collect()
        };
        let (changed, untracked) = (of_kind(false), of_kind(true));
        if !changed.is_empty() {
            write!(
                formatter,
                "local changes would be overwritten: {}",
                Listing(&changed),
            )?;
        }
        if !(changed.is_empty() || untracked.is_empty()) {
            formatter.write_str("; ")?;
        }
        if !untracked.is_empty() {
            write!(
                formatter,
                "untracked files would be overwritten: {}",
                Listing(&untracked),
            )?;
        }
        Ok(())
    }
}

/// How many paths a message names before it counts the rest.
const LISTED_PATHS: usize = 10;

struct Listing<'paths>(&'paths [RepoPath]);

impl fmt::Display for Listing<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_list(formatter, self.0.iter())
    }
}

/// What is checked out, which is no commit on a branch that has none yet.
struct Checkout(Option<CommitId>);

impl fmt::Display for Checkout {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(commit) => write!(formatter, "commit {commit}"),
            None => formatter.write_str("a branch without a commit"),
        }
    }
}

struct UnrestoredListing<'paths>(&'paths [Unrestored]);

impl fmt::Display for UnrestoredListing<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_list(formatter, self.0.iter())
    }
}

fn write_list(
    formatter: &mut fmt::Formatter<'_>,
    entries: impl ExactSizeIterator<Item: fmt::Display>,
) -> fmt::Result {
    let unlisted = entries.len().saturating_sub(LISTED_PATHS);
    for (position, entry) in entries.take(LISTED_PATHS).enumerate() {
        if position > 0 {
            formatter.write_str(", ")?;
        }
        write!(formatter, "{entry}")?;
    }
    if unlisted > 0 {
        write!(formatter, " and {unlisted} more")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
