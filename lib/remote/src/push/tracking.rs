use super::{PushStatus, PushedRef};
use crate::RemoteResult;
use gix::{
    Remote,
    bstr::ByteSlice,
    refs::{
        FullName, Target,
        transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog},
    },
    refspec::{MatchGroup, RefSpec, match_group::Item},
    remote::Direction,
};

/// Move the refs that the fetch refspecs of `remote` keep for the pushed ones, as
/// if they had been fetched.
pub(super) fn follow(remote: &Remote<'_>, pushed: &[PushedRef]) -> RemoteResult<()> {
    let repository = remote.repo();
    let specs = remote
        .refspecs(Direction::Fetch)
        .iter()
        .map(RefSpec::to_ref);
    let group = MatchGroup::from_fetch_specs(specs);
    let mut edits = Vec::new();
    for pushed in pushed {
        if matches!(pushed.status, PushStatus::Rejected(_)) {
            continue;
        }
        let item = Item {
            full_ref_name: pushed.name.as_bstr(),
            target: None,
            object: None,
        };
        let matched = group.clone().match_lhs([item].into_iter());
        for name in matched
            .mappings
            .iter()
            .filter_map(|mapping| mapping.rhs.as_ref())
        {
            let current = repository
                .try_find_reference(name.as_bstr())?
                .and_then(|reference| reference.try_id().map(gix::Id::detach));
            if current == pushed.new {
                continue;
            }
            edits.push(RefEdit {
                change: change(pushed),
                name: FullName::try_from(name.as_bstr()).map_err(gix::Error::from_error)?,
                deref: false,
            });
        }
    }
    repository.edit_references(edits)?;
    Ok(())
}

fn change(pushed: &PushedRef) -> Change {
    match pushed.new {
        Some(id) => Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: "update by push".into(),
            },
            expected: PreviousValue::Any,
            new: Target::Object(id),
        },
        None => Change::Delete {
            expected: PreviousValue::Any,
            log: RefLog::AndReference,
        },
    }
}
