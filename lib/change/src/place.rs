//! The branch that an operation adds a commit to, whether or not it is checked out.

use crate::{
    ChangeError, ChangeResult, Committed, HookCall, HookName, HookOutcome, Signing,
    commit::{CommitHooks, read_back, refuse_empty, write_message},
    commit_object::{Draft, is_signing_configured},
    conflict::{Stopped, forget},
    head::{Head, tree_of},
    hook::{is_there, run_afterwards},
    index::{LockedIndex, refuse_staged_changes, refuse_unresolved},
    message::{Encoded, decode, encode},
    refs::{branch_commit, prepare, refuse_other_worktree, update},
    transition::{LocalChanges, Transition, check},
    unfinished::{self, MERGE_MSG, ORIG_HEAD},
};
use bstr::{BString, ByteSlice};
use gitgrs_git::{BranchName, CommitId, RefName, Repository, Role, Signature, TreeId};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use gix::actor;
use std::fs;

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

    /// Move to a commit, and take the working directory along if it is checked out.
    pub(crate) fn advance(
        &self,
        local: &gix::Repository,
        advance: Advance<'_>,
        cancel: &Cancel,
    ) -> ChangeResult<()> {
        let Advance {
            to,
            log,
            author,
            is_merge,
        } = advance;
        let tip = Some(self.tip.object_id());
        let move_tip = update(self.ref_name()?, tip, to.object_id(), log);
        if !self.is_head {
            check(cancel)?;
            return prepare(local, [move_tip])?.commit(author);
        }
        let index = LockedIndex::acquire(local)?;
        refuse_unresolved(index.state())?;
        let moved = prepare(local, [move_tip])?;
        let (old, new) = (tree_of(local, self.tip)?, tree_of(local, to)?);
        Transition::between_trees(local, old, new, &index)?
            .apply::<Host>(local, index, LocalChanges::Protect, cancel)?
            .commit_after::<Host>(|| {
                if is_merge {
                    unfinished::write_id(local, ORIG_HEAD, self.tip)?;
                }
                moved.commit(author)
            })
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
    pub(crate) operation: Stopped,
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
        let author = match &self.author {
            Some(author) => author.clone(),
            None => repository.signature(Role::Author)??,
        };
        let call = match self.operation.merged() {
            Some(_) => after_merge(),
            None => HookCall::new(HookName::PostCommit, None::<String>),
        };
        let maker = Maker {
            place,
            committer: &committer,
            hooks: CommitHooks {
                repository,
                local,
                author: &author,
                cancel,
            },
        };
        let commit = if place.is_head && self.waits_for_others(local)? {
            maker.prepare_and_commit(self)?
        } else {
            maker.commit_at_once(self)?
        };
        Ok(Committed {
            commit,
            hook: place.run_afterwards(repository, call, cancel),
        })
    }

    /// The hooks that run before the commit if it goes to what is checked out. As with git,
    /// `commit-msg` has no say about a cherry-pick or a revert that nobody edits.
    fn hooks(&self) -> &'static [HookName] {
        match self.operation.merged() {
            Some(_) => &[
                HookName::PreMergeCommit,
                HookName::PrepareCommitMsg,
                HookName::CommitMsg,
            ],
            None => &[HookName::PrepareCommitMsg],
        }
    }

    /// Whether a program of the user takes part, which can take any time, refuse, look at
    /// the files and change them.
    fn waits_for_others(&self, local: &gix::Repository) -> ChangeResult<bool> {
        for name in self.hooks() {
            if is_there(local, *name)? {
                return Ok(true);
            }
        }
        is_signing_configured(local)
    }
}

/// Makes the commit of an [`Addition`].
struct Maker<'run> {
    place: &'run Place,
    committer: &'run Signature,
    hooks: CommitHooks<'run>,
}

impl Maker<'_> {
    /// Make the commit before anything else. Nothing has changed if a step fails.
    fn commit_at_once(&self, addition: Addition) -> ChangeResult<CommitId> {
        let local = self.hooks.local;
        let is_merge = addition.operation.merged().is_some();
        let message = addition.message.clone();
        let message = if is_merge {
            self.hooks.commit_msg(message)?
        } else {
            message
        };
        let (commit, log) = self.store(addition, message)?;
        let advance = Advance {
            to: commit,
            log,
            author: &actor::Signature::from(self.committer),
            is_merge,
        };
        self.place.advance(local, advance, self.hooks.cancel)?;
        Ok(commit)
    }

    /// Write the files and the index first, and let go of them before any other program
    /// runs, as git does. If a step after that fails, the operation waits for the user: what
    /// is in the files by then may be the work of somebody else, and nothing takes it back.
    fn prepare_and_commit(&self, addition: Addition) -> ChangeResult<CommitId> {
        let local = self.hooks.local;
        self.prepare(&addition)?;
        let operation = addition.operation;
        let message = addition.message.bytes.clone();
        self.commit_prepared(addition).map_err(|cause| {
            // If that cannot be read, the user has to look at it anyway.
            if !operation.is_waiting(local).unwrap_or(true) {
                return match cause {
                    // The message went away along with the operation.
                    ChangeError::File { .. } => operation.ended_by_others(),
                    cause => cause,
                };
            }
            if operation.merged().is_some() {
                // The hooks may have changed the message. The next commit runs them again, on
                // the original one. If this fails, it begins with the changed one.
                let _ = unfinished::write(local, MERGE_MSG, message);
            }
            ChangeError::Uncommitted {
                cause: Box::new(cause),
                operation: operation.operation(),
            }
        })
    }

    /// Nothing may be staged, because the commit or the abortion would take it along.
    fn prepare(&self, addition: &Addition) -> ChangeResult<()> {
        let local = self.hooks.local;
        let index = LockedIndex::acquire(local)?;
        refuse_unresolved(index.state())?;
        let Place { tip, .. } = self.place.resolve_again(local)?;
        let old = tree_of(local, tip)?;
        if index.is_born() {
            refuse_staged_changes(local, old, index.state())?;
        }
        let Encoded { bytes, encoding } = &addition.message;
        let encoding = encoding.as_ref().map(|label| label.as_bstr());
        let message = encode(local, decode(bytes.as_bstr(), encoding).as_bytes())?;
        let write_state = || {
            let message = message.bytes.as_bstr();
            addition
                .operation
                .write_state(local, tip, addition.tree, message)
                .map_err(|cause| forget(local, cause))
        };
        Transition::between_trees(local, old, addition.tree, &index)?
            .apply::<Host>(local, index, LocalChanges::Protect, self.hooks.cancel)?
            .commit_after::<Host>(write_state)
    }

    fn commit_prepared(&self, addition: Addition) -> ChangeResult<CommitId> {
        let local = self.hooks.local;
        let operation = addition.operation;
        let message = addition.message.clone();
        let message = if operation.merged().is_some() {
            self.hooks.pre_merge_commit()?;
            if !operation.is_waiting(local)? {
                return Err(operation.ended_by_others());
            }
            let path = local.current_dir().join(local.git_dir().join(MERGE_MSG));
            fs::write(&path, &message.bytes).map_err(ChangeError::file(&path))?;
            self.hooks.prepare_message(path.clone(), "merge")?;
            self.hooks.check_message(path.clone())?;
            let message = read_back(&path, message)?;
            refuse_empty(&message)?;
            message
        } else {
            let path = write_message(local, &message)?;
            self.hooks.prepare_message(path.clone(), "message")?;
            read_back(&path, message)?
        };
        let (commit, log) = self.store(addition, message)?;
        check(self.hooks.cancel)?;
        let tip = Some(self.place.tip.object_id());
        let head = self.place.ref_name()?;
        let moved = prepare(local, [update(head, tip, commit.object_id(), log)])?;
        if !operation.is_waiting(local)? {
            // The files may be back at what they were, which the commit would not say.
            return Err(operation.ended_by_others());
        }
        moved.commit(&actor::Signature::from(self.committer))?;
        unfinished::clean_up(local)?;
        Ok(commit)
    }

    /// Store the commit, which no reference names yet, and say what the logs will call it.
    fn store(&self, addition: Addition, message: Encoded) -> ChangeResult<(CommitId, BString)> {
        let log = addition.log.of(&message);
        let parents = [self.place.tip].into_iter();
        let draft = Draft {
            tree: addition.tree,
            parents: parents.chain(addition.operation.merged()).collect(),
            author: self.hooks.author,
            committer: self.committer,
            message,
            extra_headers: Vec::new(),
        };
        let commit = draft.store(self.hooks.local, Signing::AsConfigured)?;
        Ok((commit, log))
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
