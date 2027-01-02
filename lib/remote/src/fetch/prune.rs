use super::{RefUpdate, RefUpdateKind, transfer::ref_name};
use crate::RemoteResult;
use gix::{
    ObjectId, Remote, Repository,
    bstr::{BStr, BString, ByteSlice},
    refs::{
        FullName,
        transaction::{Change, PreviousValue, RefEdit, RefLog},
    },
    refspec::{MatchGroup, RefSpec, match_group::Item},
    remote::{Direction, fetch::RefMap},
};
use std::{borrow::Cow, cmp::Reverse, collections::BTreeSet, fs, path::Path};

/// Delete the refs that the refspecs of `remote` would write to and that no ref
/// of the remote is left for.
pub(super) fn delete_stale_refs(
    remote: &Remote<'_>,
    ref_map: &RefMap,
) -> RemoteResult<Vec<RefUpdate>> {
    let repository = remote.repo();
    let alive = ref_map
        .mappings
        .iter()
        .filter_map(|mapping| mapping.local.as_ref())
        .collect::<BTreeSet<_>>();
    let followed = followed_refs(remote)?;
    let (kept, stale): (Vec<_>, Vec<_>) = followed
        .into_iter()
        .partition(|(name, _)| alive.contains(name));
    // Older versions of this program could create a ref below another one. It has to go before
    // the other one can, and the fetch brings it again.
    let misplaced = kept
        .into_iter()
        .filter(|(name, _)| stale.iter().any(|(above, _)| is_below(name, above)));
    let (mut below, others): (Vec<_>, Vec<_>) = misplaced
        .chain(stale.iter().cloned())
        .partition(|(name, _)| stale.iter().any(|(above, _)| is_below(name, above)));
    below.sort_by_key(|(name, _)| Reverse(name.len()));
    for one in below {
        delete(repository, &[one])?;
    }
    delete(repository, &others)?;
    let updates = stale.into_iter().map(|(name, id)| {
        Ok(RefUpdate {
            name: ref_name(&name)?,
            old: Some(id),
            new: None,
            kind: RefUpdateKind::Deleted,
        })
    });
    updates.collect()
}

fn is_below(name: &BString, directory: &BString) -> bool {
    let rest = name.strip_prefix(directory.as_slice());
    rest.is_some_and(|rest| rest.starts_with(b"/"))
}

fn delete(repository: &Repository, refs: &[(BString, ObjectId)]) -> RemoteResult<()> {
    let mut edits = Vec::new();
    for (name, id) in refs {
        clear_place(repository, name.as_bstr())?;
        edits.push(RefEdit {
            change: Change::Delete {
                expected: PreviousValue::MustExistAndMatch((*id).into()),
                log: RefLog::AndReference,
            },
            name: FullName::from(ref_name(name)?),
            deref: false,
        });
    }
    repository.edit_references(edits)?;
    Ok(())
}

/// Remove the empty directories that git can leave in the place of a packed ref and of its log.
/// The library takes them for the files that it deletes.
fn clear_place(repository: &Repository, name: &BStr) -> RemoteResult<()> {
    let name = gix::path::from_bstr(name)?;
    let common = repository.common_dir();
    for place in [common.join(&name), common.join("logs").join(&name)] {
        if place.is_dir() {
            remove_empty_directories(&place);
        }
    }
    Ok(())
}

/// Remove a directory with the ones in it, unless there is a file somewhere.
fn remove_empty_directories(directory: &Path) {
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    entries
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .for_each(|entry| remove_empty_directories(&entry.path()));
    let _ = fs::remove_dir(directory);
}

/// The refs here that the refspecs of `remote` write to. A symbolic ref such as
/// `refs/remotes/origin/HEAD` is not one of them: no fetch writes it.
fn followed_refs(remote: &Remote<'_>) -> RemoteResult<Vec<(BString, ObjectId)>> {
    let mut refs = Vec::new();
    for reference in remote.repo().references()?.all()? {
        let reference = reference?;
        if let Some(id) = reference.try_id() {
            refs.push((reference.name().as_bstr().to_owned(), id.detach()));
        }
    }
    let specs = remote
        .refspecs(Direction::Fetch)
        .iter()
        .map(RefSpec::to_ref);
    let items = refs.iter().map(|(name, _)| Item {
        full_ref_name: name.as_bstr(),
        target: None,
        object: None,
    });
    let matched = MatchGroup::from_fetch_specs(specs)
        .match_rhs(items)
        .mappings
        .into_iter()
        .filter_map(|mapping| mapping.rhs)
        .map(Cow::into_owned)
        .collect::<BTreeSet<_>>();
    refs.retain(|(name, _)| matched.contains(name));
    Ok(refs)
}
