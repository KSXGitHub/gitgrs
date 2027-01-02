//! Operations that stopped at conflicts, and the files that git keeps about them.

use crate::{ChangeError, ChangeResult, Unfinished};
use bstr::{BString, ByteSlice};
use gitgrs_git::{CommitId, Repository};
use gix::{ObjectId, state::InProgress};
use std::{fmt::Display, fs, io, path::PathBuf};

pub(crate) const MERGE_HEAD: &str = "MERGE_HEAD";
pub(crate) const ORIG_HEAD: &str = "ORIG_HEAD";
pub(crate) const MERGE_MODE: &str = "MERGE_MODE";
pub(crate) const MERGE_MSG: &str = "MERGE_MSG";
pub(crate) const SQUASH_MSG: &str = "SQUASH_MSG";
pub(crate) const CHERRY_PICK_HEAD: &str = "CHERRY_PICK_HEAD";
pub(crate) const REVERT_HEAD: &str = "REVERT_HEAD";
pub(crate) const AUTO_MERGE: &str = "AUTO_MERGE";

/// Where git keeps a series of cherry-picks or reverts, whose list names one on each line.
pub(crate) const SERIES: &str = "sequencer";
const SERIES_LIST: &str = "sequencer/todo";

/// What git deletes once the operation is committed or aborted. The message goes
/// last, because the others decide what the next commit becomes.
const STATE_FILES: [&str; 7] = [
    MERGE_HEAD,
    CHERRY_PICK_HEAD,
    REVERT_HEAD,
    MERGE_MODE,
    AUTO_MERGE,
    SQUASH_MSG,
    MERGE_MSG,
];

/// The operation that waits for the user, if there is one.
#[must_use]
pub fn unfinished(repository: &Repository) -> Option<Unfinished> {
    current(&repository.local())
}

pub(crate) fn current(local: &gix::Repository) -> Option<Unfinished> {
    Some(match local.state()? {
        InProgress::ApplyMailbox | InProgress::ApplyMailboxRebase => Unfinished::Patches,
        InProgress::Bisect => Unfinished::Bisection,
        InProgress::CherryPick | InProgress::CherryPickSequence => Unfinished::CherryPick,
        InProgress::Merge => Unfinished::Merge,
        InProgress::Rebase | InProgress::RebaseInteractive => Unfinished::Rebase,
        InProgress::Revert | InProgress::RevertSequence => Unfinished::Revert,
    })
}

/// Whether the cherry-pick or the revert that waits is one of a series, which
/// [`abort`](crate::abort()) leaves to git.
#[must_use]
pub fn is_in_series(repository: &Repository) -> bool {
    let local = repository.local();
    let is_step = matches!(
        current(&local),
        Some(Unfinished::CherryPick | Unfinished::Revert),
    );
    is_step && path_of(&local, SERIES).exists()
}

/// Refuse to start while another operation waits, which git allows for a
/// bisection alone.
pub(crate) fn refuse(local: &gix::Repository) -> ChangeResult<()> {
    match current(local) {
        None | Some(Unfinished::Bisection) => Ok(()),
        Some(unfinished) => Err(ChangeError::Unfinished(unfinished)),
    }
}

fn path_of(local: &gix::Repository, name: &str) -> PathBuf {
    local.git_dir().join(name)
}

/// The content of a state file, if it exists.
pub(crate) fn read(local: &gix::Repository, name: &str) -> ChangeResult<Option<BString>> {
    let path = path_of(local, name);
    match fs::read(&path) {
        Ok(content) => Ok(Some(content.into())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ChangeError::file(path)(error)),
    }
}

/// The commits that a state file names, one on each line. Git writes the id of an annotated
/// tag there if the user merges one, and not that of the commit.
pub(crate) fn read_commits(local: &gix::Repository, name: &str) -> ChangeResult<Vec<CommitId>> {
    let content = read(local, name)?.unwrap_or_default();
    content
        .lines()
        .map(|line| {
            let id = ObjectId::from_hex(line.trim())
                .map_err(io::Error::other)
                .map_err(ChangeError::file(path_of(local, name)))?;
            Ok(local.find_object(id)?.peel_to_commit()?.id.into())
        })
        .collect()
}

pub(crate) fn write(
    local: &gix::Repository,
    name: &str,
    content: impl AsRef<[u8]>,
) -> ChangeResult<()> {
    let path = path_of(local, name);
    fs::write(&path, content).map_err(ChangeError::file(path))
}

/// Write a file that names a commit or a tree.
pub(crate) fn write_id(local: &gix::Repository, name: &str, id: impl Display) -> ChangeResult<()> {
    write(local, name, format!("{id}\n"))
}

/// Whether nothing of a series is left after the cherry-pick or the revert that waits, which
/// is the first one on the list of git.
fn is_last_of_series(local: &gix::Repository) -> ChangeResult<bool> {
    let is_waiting = read(local, CHERRY_PICK_HEAD)?.or(read(local, REVERT_HEAD)?);
    let list = read(local, SERIES_LIST)?;
    Ok(is_waiting.is_some() && list.is_some_and(|list| list.lines().count() <= 1))
}

fn remove_series(local: &gix::Repository) -> ChangeResult<()> {
    let directory = path_of(local, SERIES);
    fs::remove_dir_all(&directory).map_err(ChangeError::file(directory))
}

/// Delete the files of the operation that is over. If it was the last one of a series of
/// cherry-picks or reverts, the series is over as well.
pub(crate) fn clean_up(local: &gix::Repository) -> ChangeResult<()> {
    if is_last_of_series(local)? {
        remove_series(local)?;
    }
    for name in STATE_FILES {
        let path = path_of(local, name);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(ChangeError::file(path)(error)),
        }
    }
    Ok(())
}
