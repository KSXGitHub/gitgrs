//! A fetch that fails over a commit that an old tool wrote.
//!
//! The library compares the two histories by itself. It stops at a signature that git reads
//! although it would not write it.

use crate::{RemoteError, Session};
use gitgrs_git::{Ends, GitError};
use gix::{ObjectId, Repository, error::Message, remote::fetch::RefMap};

/// What the library says of a commit that it cannot read.
const COMPLAINT: &str = "A commit could not be decoded during traversal";

/// What helps if the commit is a tip, which the library reads each time.
const INSTEAD: &str = "Run git fetch in a terminal instead";

/// What helps if there are other commits on top of it. The library takes what it needs to know
/// of these from the file that the command writes.
const BEFORE: &str = "Run git commit-graph write --reachable in a terminal, and fetch again";

/// Name the commit that the library could not read, if that is why the fetch failed.
pub(super) fn explain(
    error: RemoteError,
    repository: &Repository,
    ref_map: &RefMap,
    session: &Session,
) -> RemoteError {
    let commit = is_about_commit(&error).then(|| find(repository, ref_map, session));
    match commit.flatten() {
        Some((commit, remedy)) => RemoteError::UnreadableCommit { commit, remedy },
        None => error,
    }
}

fn is_about_commit(error: &RemoteError) -> bool {
    let RemoteError::Repository(GitError::Library(error)) = error else {
        return false;
    };
    error
        .iter_errors()
        .filter_map(|error| error.downcast_ref::<Message>())
        .any(|message| message.message == COMPLAINT)
}

/// The commit, and what helps.
fn find(
    repository: &Repository,
    ref_map: &RefMap,
    session: &Session,
) -> Option<(ObjectId, &'static str)> {
    let arrived = ref_map
        .mappings
        .iter()
        .filter_map(|mapping| mapping.remote.as_id());
    let references = repository.references().ok()?;
    let here = references.all().ok()?;
    let here = here.filter_map(|reference| Some(reference.ok()?.follow_to_object().ok()?.detach()));
    let tips = arrived.map(ToOwned::to_owned).chain(here);
    let tips =
        tips.filter_map(|id| Some(repository.find_object(id).ok()?.peel_to_commit().ok()?.id));
    let tips: Vec<_> = tips.collect();
    if let Some(tip) = tips.iter().find(|tip| !is_readable(repository, **tip)) {
        return Some((*tip, INSTEAD));
    }
    let ends = Ends {
        tips,
        hidden: Vec::new(),
    };
    let mut commits = ends.newest_first(repository).ok()?;
    let commits = commits
        .by_ref()
        .map_while(Result::ok)
        .map(|commit| commit.id);
    let commit = commits
        .take_while(|_| !session.cancel.is_cancelled())
        .find(|commit| !is_readable(repository, *commit))?;
    Some((commit, BEFORE))
}

fn is_readable(repository: &Repository, commit: ObjectId) -> bool {
    let Ok(commit) = repository.find_commit(commit) else {
        return true;
    };
    [commit.author(), commit.committer()]
        .into_iter()
        .map(|signature| signature.map(|signature| signature.time()))
        .all(|time| matches!(time, Ok(Ok(_))))
}
