use crate::{RemoteResult, ancestry::Ancestry, push::Command};
use gitgrs_git::{RefKind, RefName};
use gix::{ObjectId, Repository, bstr::ByteSlice, objs::Kind, refs::FullName};

/// Why `repository` does not take a command.
pub(super) fn refusal(
    repository: &Repository,
    ancestry: &mut Ancestry<'_>,
    command: &Command,
) -> RemoteResult<Option<String>> {
    let Command { name, old, new } = command;
    if name.kind() != RefKind::Branch {
        return Ok(None);
    }
    let is_protected =
        refuses(repository, "receive.denyCurrentBranch") && is_checked_out(repository, name)?;
    let reason = match (old, new) {
        _ if is_protected => Some("branch is currently checked out"),
        (_, None) => refuses_deletion(repository, name)?,
        (_, Some(new)) if !is_commit(repository, *new)? => {
            Some("failed to update ref: a branch has to point at a commit")
        }
        (Some(old), Some(new)) => refuses_move(repository, ancestry, *old, *new)?,
        (None, Some(_)) => None,
    };
    Ok(reason.map(str::to_owned))
}

fn refuses_deletion(repository: &Repository, name: &RefName) -> RemoteResult<Option<&'static str>> {
    if is_set(repository, "receive.denyDeletes") {
        return Ok(Some("deletion prohibited"));
    }
    let is_current = repository
        .head_name()?
        .is_some_and(|head| is_named(&head, name))
        || is_checked_out(repository, name)?;
    let is_refused = is_current && refuses(repository, "receive.denyDeleteCurrent");
    Ok(is_refused.then_some("deletion of the current branch prohibited"))
}

fn refuses_move(
    repository: &Repository,
    ancestry: &mut Ancestry<'_>,
    old: ObjectId,
    new: ObjectId,
) -> RemoteResult<Option<&'static str>> {
    if !is_set(repository, "receive.denyNonFastForwards") {
        return Ok(None);
    }
    if !is_commit(repository, old)? {
        return Ok(Some("bad ref"));
    }
    let is_fast_forward = ancestry.is_ancestor(old, new)?;
    Ok((!is_fast_forward).then_some("non-fast-forward"))
}

fn is_commit(repository: &Repository, id: ObjectId) -> RemoteResult<bool> {
    Ok(repository.find_header(id)?.kind() == Kind::Commit)
}

fn is_set(repository: &Repository, key: &str) -> bool {
    repository
        .config_snapshot()
        .boolean(key)
        .unwrap_or_default()
}

/// Whether a setting whose default is to refuse says anything else. What asks for
/// the working directory to be updated along with the branch is a refusal too,
/// since nothing here does that.
fn refuses(repository: &Repository, key: &str) -> bool {
    let config = repository.config_snapshot();
    let allows = config.string(key).is_some_and(|value| {
        ["ignore", "warn"]
            .iter()
            .any(|allowed| value.as_bstr() == *allowed)
    });
    !allows && config.boolean(key).unwrap_or(true)
}

/// Whether the branch is the current one of any working directory.
fn is_checked_out(repository: &Repository, name: &RefName) -> RemoteResult<bool> {
    let is_current = |repository: &Repository| -> RemoteResult<bool> {
        Ok(repository
            .head_name()?
            .is_some_and(|head| is_named(&head, name)))
    };
    let main = repository.main_repo()?;
    if !main.is_bare() && is_current(&main)? {
        return Ok(true);
    }
    for worktree in repository.worktrees()? {
        if is_current(&worktree.into_repo_with_possibly_inaccessible_worktree()?)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_named(head: &FullName, name: &RefName) -> bool {
    head.as_bstr() == name.as_bstr()
}
