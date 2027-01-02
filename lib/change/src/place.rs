//! The branch that an operation adds a commit to, whether or not it is checked out.

use crate::{
    ChangeError, ChangeResult, Committed, HookCall, HookName, HookOutcome, Signing,
    commit::CommitHooks,
    commit_object::Draft,
    head::{Head, tree_of},
    hook::run_afterwards,
    index::{LockedIndex, confirm_lock, lock_path, refuse_unresolved},
    message::Encoded,
    refs::{branch_commit, prepare, refuse_other_worktree, update},
    transition::{LocalChanges, Transition, check},
    unfinished::{self, ORIG_HEAD},
};
use bstr::BString;
use gitgrs_git::{BranchName, CommitId, RefName, Repository, Role, Signature, TreeId};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use gix::actor;
use std::path::PathBuf;

/// Where a new commit goes.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Destination {
    /// The branch that is checked out, or a detached `HEAD`.
    #[default]
    Head,
    /// A branch. If it is not checked out, the working directory stays as it is.
    Branch(BranchName),
}

/// A destination as it was when it was looked up.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Place {
    /// Nothing for a detached `HEAD`.
    pub(crate) branch: Option<BranchName>,
    pub(crate) is_head: bool,
    pub(crate) tip: CommitId,
}

impl Place {
    pub(crate) fn resolve(
        local: &gix::Repository,
        destination: &Destination,
    ) -> ChangeResult<Self> {
        let head = Head::read(local)?;
        match destination {
            Destination::Branch(branch) if !head.is_on(branch) => {
                refuse_other_worktree(local, branch)?;
                Ok(Self {
                    branch: Some(branch.clone()),
                    is_head: false,
                    tip: branch_commit(local, branch)?,
                })
            }
            _ => {
                unfinished::refuse(local)?;
                Ok(Self {
                    branch: head.ref_name().and_then(RefName::branch),
                    is_head: true,
                    tip: head.commit().ok_or(ChangeError::NoCommitYet)?,
                })
            }
        }
    }

    /// Look the same place up again, and fail if it has moved.
    pub(crate) fn resolve_again(&self, local: &gix::Repository) -> ChangeResult<Self> {
        let destination = match &self.branch {
            Some(branch) => Destination::Branch(branch.clone()),
            None => Destination::Head,
        };
        let now = Self::resolve(local, &destination)?;
        if (&now.branch, now.tip) == (&self.branch, self.tip) {
            Ok(now)
        } else {
            Err(ChangeError::RefMoved(self.ref_name()?))
        }
    }

    /// The reference to move. That of `HEAD` moves the branch along.
    fn ref_name(&self) -> ChangeResult<RefName> {
        Ok(match &self.branch {
            Some(branch) if !self.is_head => branch.ref_name()?,
            _ => RefName::new("HEAD")?,
        })
    }

    /// Take the working directory along to a tree if the place is checked out, and do
    /// `last_step`, which moves the place to a commit of that tree. Nothing has changed if
    /// the step fails.
    pub(crate) fn advance<Done>(
        &self,
        local: &gix::Repository,
        tree: TreeId,
        cancel: &Cancel,
        last_step: impl FnOnce() -> ChangeResult<Done>,
    ) -> ChangeResult<Done> {
        if !self.is_head {
            check(cancel)?;
            return last_step();
        }
        let index = LockedIndex::acquire(local)?;
        refuse_unresolved(index.state())?;
        Transition::between_trees(local, tree_of(local, self.tip)?, tree, &index)?
            .apply::<Host>(local, index, LocalChanges::Protect, cancel)?
            .commit_after::<Host, _>(last_step)
    }

    /// Have the reference name another commit.
    pub(crate) fn move_to(
        &self,
        local: &gix::Repository,
        advance: Advance<'_>,
    ) -> ChangeResult<()> {
        let Advance {
            to,
            log,
            author,
            is_merge,
        } = advance;
        let tip = Some(self.tip.object_id());
        let moved = prepare(local, [update(self.ref_name()?, tip, to.object_id(), log)])?;
        if self.is_head {
            confirm_lock(local.index_path())?;
            if is_merge {
                unfinished::write_id(local, ORIG_HEAD, self.tip)?;
            }
        }
        moved.commit(author)
    }

    /// The index that holds the tree of [`Self::advance`] during its last step, if one does.
    fn index(&self, local: &gix::Repository) -> PathBuf {
        let index = local.index_path();
        let path = if self.is_head {
            lock_path(index)
        } else {
            index
        };
        local.current_dir().join(path)
    }
}

/// How a place moves.
pub(crate) struct Advance<'run> {
    pub(crate) to: CommitId,
    pub(crate) log: BString,
    /// Who the log says it was.
    pub(crate) author: &'run actor::Signature,
    /// Whether git remembers where the place was, which it does for merges alone.
    pub(crate) is_merge: bool,
}

pub(crate) struct Addition {
    pub(crate) tree: TreeId,
    /// The second parent of a merge.
    pub(crate) merged: Option<CommitId>,
    /// Nobody for the configured author.
    pub(crate) author: Option<Signature>,
    pub(crate) message: Encoded,
    pub(crate) log: Log,
}

/// What the logs of references say about a new commit.
pub(crate) enum Log {
    /// What was done, and the subject that the commit has in the end.
    Subject { operation: &'static str },
    /// The same whatever the message is.
    Fixed(BString),
}

impl Log {
    fn of(self, message: &Encoded) -> BString {
        match self {
            Self::Subject { operation } => [operation.as_bytes(), b": ", &message.subject()]
                .concat()
                .into(),
            Self::Fixed(log) => log,
        }
    }
}

impl Addition {
    pub(crate) fn commit(
        self,
        repository: &Repository,
        local: &gix::Repository,
        place: &Place,
        cancel: &Cancel,
    ) -> ChangeResult<Committed> {
        let committer = repository.signature(Role::Committer)??;
        let author = match self.author {
            Some(author) => author,
            None => repository.signature(Role::Author)??,
        };
        let commit = place.advance(local, self.tree, cancel, || {
            let hooks = CommitHooks {
                repository,
                local,
                index: place.index(local),
                author: &author,
                cancel,
            };
            if self.merged.is_some() && place.is_head {
                hooks.pre_merge_commit()?;
            }
            let message = hooks.commit_msg(self.message)?;
            let log = self.log.of(&message);
            let draft = Draft {
                tree: self.tree,
                parents: [place.tip].into_iter().chain(self.merged).collect(),
                author: &author,
                committer: &committer,
                message,
                extra_headers: Vec::new(),
            };
            let commit = draft.store(local, Signing::AsConfigured)?;
            check(cancel)?;
            let advance = Advance {
                to: commit,
                log,
                author: &actor::Signature::from(&committer),
                is_merge: self.merged.is_some(),
            };
            place.move_to(local, advance)?;
            Ok(commit)
        })?;
        let call = match self.merged {
            Some(_) => after_merge(),
            None => HookCall::new(HookName::PostCommit, None::<String>),
        };
        Ok(Committed {
            commit,
            hook: place.run_afterwards(repository, call, cancel),
        })
    }
}

impl Place {
    /// Run a hook that looks at what is checked out.
    pub(crate) fn run_afterwards(
        &self,
        repository: &Repository,
        call: HookCall,
        cancel: &Cancel,
    ) -> HookOutcome {
        if self.is_head {
            run_afterwards(repository, call, cancel)
        } else {
            HookOutcome::Absent
        }
    }
}

/// Tells the hook that it was no `git merge --squash`.
const NO_SQUASH: &str = "0";

pub(crate) fn after_merge() -> HookCall {
    HookCall::new(HookName::PostMerge, [NO_SQUASH])
}
