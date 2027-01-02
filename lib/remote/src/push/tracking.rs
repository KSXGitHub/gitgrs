use super::{PushStatus, PushedRef};
use crate::{RemoteError, RemoteResult, ref_names::Obstacle};
use derive_more::Display;
use gitgrs_git::RefName;
use gix::{
    Remote, Repository,
    bstr::{BStr, BString, ByteSlice},
    refs::{
        FullName, Target,
        transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog},
    },
    refspec::{MatchGroup, RefSpec, match_group::Item},
    remote::Direction,
};

/// A ref that stays where it was although a pushed one that it follows has moved.
#[derive(Display)]
#[display("cannot move {name}: {reason}")]
pub(super) struct LeftBehind {
    name: BString,
    reason: RemoteError,
}

/// Move the refs that the fetch refspecs of `remote` keep for the pushed ones, as
/// if they had been fetched. The push has succeeded whatever happens here, and the
/// next fetch moves the refs that are left behind.
pub(super) fn follow(remote: &Remote<'_>, pushed: &[PushedRef]) -> Vec<LeftBehind> {
    let specs = remote
        .refspecs(Direction::Fetch)
        .iter()
        .map(RefSpec::to_ref);
    let group = MatchGroup::from_fetch_specs(specs);
    let mut left_behind = Vec::new();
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
            .into_iter()
            .filter_map(|mapping| mapping.rhs)
        {
            if let Err(reason) = set(remote.repo(), name.as_bstr(), pushed) {
                let name = name.into_owned();
                left_behind.push(LeftBehind { name, reason });
            }
        }
    }
    left_behind
}

fn set(repository: &Repository, name: &BStr, pushed: &PushedRef) -> RemoteResult<()> {
    let current = repository
        .try_find_reference(name)?
        .and_then(|reference| reference.try_id().map(gix::Id::detach));
    if current == pushed.new {
        return Ok(());
    }
    let name = FullName::try_from(name).map_err(gix::Error::from_error)?;
    if current.is_none() {
        let wanted = RefName::from(name.as_ref());
        if let Some(obstacle) = Obstacle::find(repository, [&wanted].into_iter())? {
            return Err(obstacle.into());
        }
    }
    repository.edit_reference(RefEdit {
        change: change(pushed),
        name,
        deref: false,
    })?;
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
