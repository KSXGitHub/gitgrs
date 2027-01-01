use crate::{
    RemoteResult,
    push::{Command, is_ancestor},
};
use gitgrs_git::RefName;
use gix::{Repository, bstr::ByteSlice, objs::Kind, refs::FullName};

/// Why the configuration of `repository` does not allow a command.
pub(super) fn refusal(repository: &Repository, command: &Command) -> RemoteResult<Option<String>> {
    let reason = match command.new {
        None => refuses_deletion(repository, &command.name)?,
        Some(_) => refuses_update(repository, command)?,
    };
    Ok(reason.map(str::to_owned))
}

fn refuses_deletion(repository: &Repository, name: &RefName) -> RemoteResult<Option<&'static str>> {
    if is_set(repository, "receive.denyDeletes") {
        return Ok(Some("deletion prohibited"));
    }
    let is_current = repository
        .head_name()?
        .is_some_and(|head| is_named(&head, name));
    let is_refused = is_current && refuses(repository, "receive.denyDeleteCurrent");
    Ok(is_refused.then_some("deletion of the current branch prohibited"))
}

fn refuses_update(
    repository: &Repository,
    command: &Command,
) -> RemoteResult<Option<&'static str>> {
    if refuses(repository, "receive.denyCurrentBranch")
        && is_checked_out(repository, &command.name)?
    {
        return Ok(Some("branch is currently checked out"));
    }
    let (Some(old), Some(new)) = (command.old, command.new) else {
        return Ok(None);
    };
    if !is_set(repository, "receive.denyNonFastForwards") {
        return Ok(None);
    }
    for id in [old, new] {
        if repository.find_header(id)?.kind() != Kind::Commit {
            return Ok(None);
        }
    }
    let is_fast_forward = is_ancestor(repository, old, new)?;
    Ok((!is_fast_forward).then_some("non-fast-forward"))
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
        Ok(!repository.is_bare()
            && repository
                .head_name()?
                .is_some_and(|head| is_named(&head, name)))
    };
    if is_current(&repository.main_repo()?)? {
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
