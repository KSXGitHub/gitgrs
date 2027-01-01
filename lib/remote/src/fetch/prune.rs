use super::{RefUpdate, RefUpdateKind, transfer::ref_name};
use crate::RemoteResult;
use gix::{
    ObjectId, Remote,
    bstr::{BString, ByteSlice},
    refs::{
        FullName,
        transaction::{Change, PreviousValue, RefEdit, RefLog},
    },
    refspec::{MatchGroup, RefSpec, match_group::Item},
    remote::{Direction, fetch::RefMap},
};
use std::{borrow::Cow, collections::BTreeSet};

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
    let stale = followed_refs(remote)?
        .into_iter()
        .filter(|(name, _)| !alive.contains(name))
        .collect::<Vec<_>>();
    let mut edits = Vec::new();
    let mut updates = Vec::new();
    for (name, id) in stale {
        let name = ref_name(&name)?;
        edits.push(RefEdit {
            change: Change::Delete {
                expected: PreviousValue::MustExistAndMatch(id.into()),
                log: RefLog::AndReference,
            },
            name: FullName::from(name.clone()),
            deref: false,
        });
        updates.push(RefUpdate {
            name,
            old: Some(id),
            new: None,
            kind: RefUpdateKind::Deleted,
        });
    }
    repository.edit_references(edits)?;
    Ok(updates)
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
