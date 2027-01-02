use crate::{
    BranchUse, ChangeError, ChangeResult,
    branch_use::refuse_use,
    config::{Section, lock_local},
    head::LockedHead,
    reflog,
    refs::{branch_commit, edit, target, update},
    rename::{refuse_obstacles, rename_refs},
};
use bstr::BString;
use gitgrs_git::{BranchName, CommitId, RefKind, RefName, RemoteRef, Repository};
use gix::{
    config::File,
    refs::{FullName, Target},
    repository::branch::delete::CheckedOutError,
};
use std::collections::BTreeMap;

/// Create a branch at a commit, without checking it out.
///
/// `upstream` is what [`set_upstream`] takes.
pub fn create_branch(
    repository: &Repository,
    branch: &BranchName,
    at: CommitId,
    upstream: Option<&RefName>,
) -> ChangeResult<()> {
    let local = repository.local();
    let name = refuse_taken(&local, branch, |_| false)?;
    let upstream = upstream
        .map(|upstream| Upstream::find(&local, upstream))
        .transpose()?;
    let author = reflog::author(repository)?;
    let message = format!("branch: Created from {at}");
    edit(
        &local,
        [update(name, None, at.object_id(), message)],
        &author,
    )?;
    match upstream {
        Some(upstream) => upstream.configure(&local, branch),
        None => Ok(()),
    }
}

/// Check that a new branch can have the name, and return it in full.
fn refuse_taken(
    local: &gix::Repository,
    branch: &BranchName,
    is_leaving: impl Fn(&RefName) -> bool,
) -> ChangeResult<RefName> {
    if branch.as_bstr() == "HEAD" {
        return Err(ChangeError::ReservedName(branch.clone()));
    }
    let name = branch.ref_name()?;
    if target(local, &name)?.is_some() {
        return Err(ChangeError::BranchExists(branch.clone()));
    }
    refuse_obstacles(local, &name, is_leaving)?;
    Ok(name)
}

/// Rename a branch with its log and its configuration. `HEAD` follows if the
/// branch is checked out.
pub fn rename_branch(
    repository: &Repository,
    from: &BranchName,
    to: &BranchName,
) -> ChangeResult<()> {
    let local = repository.local();
    branch_commit(&local, from)?;
    let old = from.ref_name()?;
    let new = refuse_taken(&local, to, |name| *name == old)?;
    refuse_use(&local, from)?;
    let author = reflog::author(repository)?;
    let head = LockedHead::acquire(&local)?;
    let mut config = lock_local(&local)?;
    Section::of_branch(from).rename(&mut config, to.as_bstr())?;
    let names = BTreeMap::from([(old, new.clone())]);
    rename_refs(&local, &names, &author, "Branch")?;
    if head.current.is_on(from) {
        head.follow_rename(&local, &new, &author)?;
    }
    config.commit()?;
    Ok(())
}

/// Which branches hold every commit of another one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MergeState {
    pub into_head: bool,
    /// Nothing for a branch without an upstream, or whose upstream is gone.
    pub into_upstream: Option<bool>,
}

impl MergeState {
    /// Whether deleting the branch loses nothing, by the rule of `git branch -d`.
    #[must_use]
    pub fn is_merged(self) -> bool {
        self.into_upstream.unwrap_or(self.into_head)
    }
}

/// Find out whether a branch is merged, to warn the user before
/// [`delete_branch`], which does not ask.
pub fn merge_state(repository: &Repository, branch: &BranchName) -> ChangeResult<MergeState> {
    let local = repository.local();
    let name = branch.ref_name()?;
    let commit = branch_commit(&local, branch)?.object_id();
    let is_in = |other: gix::ObjectId| -> ChangeResult<bool> {
        Ok(commit == other || local.is_ancestor(commit, other)?)
    };
    let into_head = match local.head()?.try_peel_to_id()? {
        Some(head) => is_in(head.detach())?,
        None => false,
    };
    let fetch = gix::remote::Direction::Fetch;
    let remote = local.branch_remote_name(branch.as_bstr(), fetch);
    let upstream = if remote.is_some_and(|remote| remote.as_bstr() == ".") {
        // The upstream is a local branch.
        local.branch_remote_ref_name(name.full_name(), fetch)
    } else {
        local.branch_remote_tracking_ref_name(name.full_name(), fetch)
    };
    let upstream = match upstream {
        Some(Ok(upstream)) => local.try_find_reference(&upstream)?,
        _ => None,
    };
    let into_upstream = match upstream {
        Some(mut upstream) => Some(is_in(upstream.peel_to_commit()?.id)?),
        None => None,
    };
    Ok(MergeState {
        into_head,
        into_upstream,
    })
}

/// Delete a branch with its log and its configuration, merged or not.
pub fn delete_branch(repository: &Repository, branch: &BranchName) -> ChangeResult<()> {
    let mut local = repository.local();
    refuse_use(&local, branch)?;
    let name = branch.ref_name()?;
    let target = target(&local, &name)?.ok_or_else(|| ChangeError::NoSuchBranch(branch.clone()))?;
    local
        .delete_local_branches_if_unchanged([(FullName::from(name), Target::clone(&target))])
        .map_err(|error| match error.downcast_any_ref::<CheckedOutError>() {
            Some(CheckedOutError { worktree_dirs, .. }) => ChangeError::BranchInUse {
                branch: branch.clone(),
                by: BranchUse::CheckedOut,
                work_dir: worktree_dirs.first().cloned().unwrap_or_default(),
            },
            None => error.into(),
        })
}

/// Let a branch follow another one: a remote's as it is known here, such as
/// `refs/remotes/origin/main`, or a local one.
pub fn set_upstream(
    repository: &Repository,
    branch: &BranchName,
    upstream: &RefName,
) -> ChangeResult<()> {
    let local = repository.local();
    branch_commit(&local, branch)?;
    Upstream::find(&local, upstream)?.configure(&local, branch)
}

/// Let a branch follow a ref of a remote, whether or not that is fetched.
pub fn follow_remote_ref(
    repository: &Repository,
    branch: &BranchName,
    followed: &RemoteRef,
) -> ChangeResult<()> {
    let local = repository.local();
    branch_commit(&local, branch)?;
    let upstream = Upstream {
        remote: followed.remote.as_bstr().to_owned(),
        merge: followed.name.as_bstr().to_owned(),
    };
    upstream.configure(&local, branch)
}

pub fn unset_upstream(repository: &Repository, branch: &BranchName) -> ChangeResult<()> {
    let mut config = lock_local(&repository.local())?;
    let section = Section::of_branch(branch);
    section.unset(&mut config, "remote")?;
    section.unset(&mut config, "merge")?;
    config.commit()?;
    Ok(())
}

/// How the configuration names an upstream.
struct Upstream {
    remote: BString,
    /// The name that the branch has in the remote.
    merge: BString,
}

impl Upstream {
    fn find(local: &gix::Repository, upstream: &RefName) -> ChangeResult<Self> {
        let untracked = || ChangeError::NotTracked(upstream.clone());
        match upstream.kind() {
            RefKind::Branch => Ok(Self {
                remote: ".".into(),
                merge: upstream.as_bstr().to_owned(),
            }),
            RefKind::RemoteBranch => {
                let (merge, remote) = local
                    .upstream_branch_and_remote_for_tracking_branch(upstream.full_name())?
                    .ok_or_else(untracked)?;
                let remote = remote.name().ok_or_else(untracked)?;
                Ok(Self {
                    remote: remote.as_bstr().to_owned(),
                    merge: merge.as_bstr().to_owned(),
                })
            }
            _ => Err(untracked()),
        }
    }

    fn write(&self, config: &mut File, branch: &BranchName) -> ChangeResult<()> {
        let section = Section::of_branch(branch);
        section.set(config, "remote", self.remote.as_ref())?;
        section.set(config, "merge", self.merge.as_ref())
    }

    fn configure(&self, local: &gix::Repository, branch: &BranchName) -> ChangeResult<()> {
        let mut config = lock_local(local)?;
        self.write(&mut config, branch)?;
        config.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
