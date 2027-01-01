//! The list of stashes, which is the log of `refs/stash` with the newest last.

use super::{ref_name, signature};
use crate::{
    ChangeError, ChangeResult, reflog,
    refs::{delete, prepare, update},
};
use bstr::ByteSlice;
use gitgrs_git::{CommitId, Repository, Stash};
use gix::{
    ObjectId, actor,
    refs::{Target, store::WriteReflog},
};
use std::io;

struct Entry<'log> {
    /// The stash before this one, or zeros.
    previous: ObjectId,
    commit: ObjectId,
    /// The space after the ids, and all that follows but the line break.
    rest: &'log [u8],
}

fn take_id(input: &[u8]) -> Option<(ObjectId, &[u8])> {
    let end = input.find_byte(b' ')?;
    let (id, rest) = input.split_at_checked(end)?;
    Some((ObjectId::from_hex(id).ok()?, rest))
}

fn parse_entry(line: &[u8]) -> Option<Entry<'_>> {
    let (previous, rest) = take_id(line)?;
    let (commit, rest) = take_id(rest.strip_prefix(b" ")?)?;
    Some(Entry {
        previous,
        commit,
        rest,
    })
}

fn parse(log: &[u8]) -> ChangeResult<Vec<Entry<'_>>> {
    let entries: Option<Vec<_>> = log.lines().map(parse_entry).collect();
    entries.ok_or_else(|| {
        let error = io::Error::new(io::ErrorKind::InvalidData, "the log of stashes is damaged");
        ChangeError::file("logs/refs/stash")(error)
    })
}

fn read(local: &gix::Repository) -> ChangeResult<Vec<u8>> {
    Ok(reflog::read(local, &ref_name()?)?.unwrap_or_default())
}

/// Where the stash is in the log, if it is still the one that the user saw.
fn locate(entries: &[Entry<'_>], stash: &Stash) -> ChangeResult<usize> {
    let mut positions = entries.iter().enumerate().rev();
    positions
        .nth(stash.index)
        .filter(|(_, entry)| entry.commit == stash.commit.object_id())
        .map(|(position, _)| position)
        .ok_or(ChangeError::NoSuchStash(stash.index))
}

pub(super) fn check(local: &gix::Repository, stash: &Stash) -> ChangeResult<()> {
    locate(&parse(&read(local)?)?, stash)?;
    Ok(())
}

/// The log without the entry at `position`, whose neighbours get linked.
fn without(entries: &[Entry<'_>], position: usize) -> Vec<u8> {
    let removed = entries.get(position).map(|entry| entry.previous);
    let mut log = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if index == position {
            continue;
        }
        let is_next = index.checked_sub(1) == Some(position);
        let previous = removed.filter(|_| is_next).unwrap_or(entry.previous);
        let ids = format!("{previous} {}", entry.commit);
        log.extend_from_slice(ids.as_bytes());
        log.extend_from_slice(entry.rest);
        log.push(b'\n');
    }
    log
}

/// Take a stash off the list, and with it the changes that it holds.
pub fn drop_stash(repository: &Repository, stash: &Stash) -> ChangeResult<()> {
    remove(repository, |entries| locate(entries, stash))
}

/// Take a stash off the list that could not be finished, whatever was added since.
pub(super) fn withdraw(repository: &Repository, stash: CommitId) -> ChangeResult<()> {
    remove(repository, |entries| {
        let mut commits = entries.iter().map(|entry| entry.commit);
        let position = commits.rposition(|commit| commit == stash.object_id());
        position.ok_or(ChangeError::NoSuchStash(0))
    })
}

fn remove(
    repository: &Repository,
    find: impl FnOnce(&[Entry<'_>]) -> ChangeResult<usize>,
) -> ChangeResult<()> {
    let mut local = repository.local();
    // The log is rewritten here, and the library must not add to it.
    local.refs.write_reflog = WriteReflog::Disable;
    let name = ref_name()?;
    let log = read(&local)?;
    let entries = parse(&log)?;
    let remaining = without(&entries, find(&entries)?);
    let newest = |entries: &[Entry<'_>]| entries.last().map(|entry| entry.commit);
    let edit = match (newest(&entries), newest(&parse(&remaining)?)) {
        (Some(from), None) => delete(name.clone(), Target::Object(from)),
        (Some(from), Some(to)) => update(name.clone(), Some(from), to, ""),
        (None, _) => return Err(ChangeError::NoSuchStash(0)),
    };
    let prepared = prepare(&local, [edit])?;
    // Another program can have added a stash before the lock was taken.
    if read(&local)? != log {
        return Err(ChangeError::RefMoved(name));
    }
    if !remaining.is_empty() {
        reflog::replace(&local, &name, &remaining)?;
    }
    prepared.commit(&actor::Signature::from(&signature(repository)?))
}
