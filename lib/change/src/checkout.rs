use crate::{
    ChangeResult, HookCall, HookName, HookOutcome,
    head::{Destination, LockedHead, tree_of},
    hook::run_afterwards,
    index::{LockedIndex, refuse_unresolved},
    reflog,
    refs::{branch_commit, refuse_other_worktree},
    transition::{LocalChanges, Transition},
    unfinished,
    worktree::FsEdit,
};
use gitgrs_git::{BranchName, CommitId, Repository};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use gix::ObjectId;

/// What to check out.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CheckoutTarget {
    Branch(BranchName),
    /// A commit without a branch, which detaches `HEAD`.
    Commit(CommitId),
}

/// Check out a branch or a commit, and keep local changes to files that it does
/// not touch.
///
/// Nothing changes if it would overwrite a local change, which is
/// [`ChangeError::Collisions`](crate::ChangeError::Collisions). Otherwise the
/// result is that of the `post-checkout` hook.
pub fn checkout(
    repository: &Repository,
    target: &CheckoutTarget,
    cancel: &Cancel,
) -> ChangeResult<HookOutcome> {
    checkout_on::<Host>(repository, target, cancel)
}

pub(crate) fn checkout_on<Sys: FsEdit>(
    repository: &Repository,
    target: &CheckoutTarget,
    cancel: &Cancel,
) -> ChangeResult<HookOutcome> {
    let local = repository.local();
    unfinished::refuse(&local)?;
    let destination = match target {
        CheckoutTarget::Branch(branch) => {
            refuse_other_worktree(&local, branch)?;
            Destination {
                branch: Some(branch.clone()),
                commit: branch_commit(&local, branch)?,
            }
        }
        CheckoutTarget::Commit(commit) => Destination {
            branch: None,
            commit: *commit,
        },
    };
    let index = LockedIndex::acquire(&local)?;
    refuse_unresolved(index.state())?;
    let head = LockedHead::acquire(&local)?;
    let old = head.current.tree(&local)?;
    let new = tree_of(&local, destination.commit)?;
    let before = head.current.commit();
    let author = reflog::author(repository)?;
    Transition::between_trees(&local, old, new, &index)?
        .apply::<Sys>(&local, index, LocalChanges::Protect, cancel)?
        .commit_after::<Sys>(|| head.switch(&local, &destination, &author))?;
    let call = HookCall::after_checkout(before, destination.commit);
    Ok(run_afterwards(repository, call, cancel))
}

/// Tells the hook that it was not a checkout of single files.
const WHOLE_TREE: &str = "1";

impl HookCall {
    /// Tell the `post-checkout` hook which commit replaced which.
    pub(crate) fn after_checkout(from: Option<CommitId>, to: CommitId) -> Self {
        let to = to.object_id();
        let from = from
            .map(CommitId::object_id)
            .unwrap_or(ObjectId::null(to.kind()));
        let arguments = [from.to_string(), to.to_string(), WHOLE_TREE.to_owned()];
        Self::new(HookName::PostCheckout, arguments)
    }
}

#[cfg(test)]
mod tests;
