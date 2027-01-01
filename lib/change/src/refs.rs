//! Changing references under git's locks.

use crate::{ChangeError, ChangeResult};
use gitgrs_git::{BranchName, CommitId, RefName};
use gix::{
    ObjectId,
    actor::Signature,
    lock::acquire::Fail,
    refs::{
        FullName, Target,
        file::{
            Transaction,
            transaction::prepare::{MustNotExist, ReferenceOutOfDate},
        },
        transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog},
    },
};
use std::{path::PathBuf, time::Duration};

/// How long to wait for another program to let go of a reference.
pub(crate) const LOCK_PATIENCE: Fail = Fail::AfterDurationWithBackoff(Duration::from_millis(100));
/// The file with all the packed references is held for longer.
const PACKED_LOCK_PATIENCE: Fail = Fail::AfterDurationWithBackoff(Duration::from_secs(1));

/// Locked references whose new values are written but not in place. Dropping it
/// leaves them as they were.
pub(crate) struct Prepared<'repo> {
    transaction: Transaction<'repo, 'repo>,
}

pub(crate) fn prepare(
    local: &gix::Repository,
    edits: impl IntoIterator<Item = RefEdit>,
) -> ChangeResult<Prepared<'_>> {
    let transaction = local
        .refs
        .transaction()
        .prepare(edits, LOCK_PATIENCE, PACKED_LOCK_PATIENCE)
        .map_err(explain)?;
    Ok(Prepared { transaction })
}

fn explain(error: gix::Error) -> ChangeError {
    let moved = error
        .downcast_any_ref::<ReferenceOutOfDate>()
        .map(|moved| &moved.full_name)
        .or_else(|| {
            error
                .downcast_any_ref::<MustNotExist>()
                .map(|moved| &moved.full_name)
        })
        .cloned()
        .map(RefName::new)
        .and_then(Result::ok);
    match moved {
        Some(name) => ChangeError::RefMoved(name),
        None => error.into(),
    }
}

impl Prepared<'_> {
    pub(crate) fn commit(self, author: &Signature) -> ChangeResult<()> {
        let mut time = gix::date::parse::TimeBuf::default();
        self.transaction.commit(author.to_ref(&mut time))?;
        Ok(())
    }
}

/// Change references at once, or none of them.
pub(crate) fn edit(
    local: &gix::Repository,
    edits: impl IntoIterator<Item = RefEdit>,
    author: &Signature,
) -> ChangeResult<()> {
    prepare(local, edits)?.commit(author)
}

/// Move a reference from `from`, or create it. An edit of `HEAD` moves the branch
/// that it is on and writes to both logs.
pub(crate) fn update(
    name: RefName,
    from: Option<ObjectId>,
    to: ObjectId,
    message: impl Into<bstr::BString>,
) -> RefEdit {
    RefEdit {
        change: Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: message.into(),
            },
            expected: match from {
                Some(from) => PreviousValue::MustExistAndMatch(Target::Object(from)),
                None => PreviousValue::MustNotExist,
            },
            new: Target::Object(to),
        },
        deref: name.as_bstr() == "HEAD",
        name: name.into(),
    }
}

pub(crate) fn delete(name: RefName, from: Target) -> RefEdit {
    RefEdit {
        change: Change::Delete {
            expected: PreviousValue::MustExistAndMatch(from),
            log: RefLog::AndReference,
        },
        name: name.into(),
        deref: false,
    }
}

/// What a reference holds, without following it.
pub(crate) fn target(local: &gix::Repository, name: &RefName) -> ChangeResult<Option<Target>> {
    let reference = local.try_find_reference(name.full_name())?;
    Ok(reference.map(|reference| reference.inner().target.clone()))
}

/// The commit that a branch is at.
pub(crate) fn branch_commit(
    local: &gix::Repository,
    branch: &BranchName,
) -> ChangeResult<CommitId> {
    let name = branch.ref_name()?;
    let mut reference = local
        .try_find_reference(name.full_name())?
        .ok_or_else(|| ChangeError::NoSuchBranch(branch.clone()))?;
    Ok(reference.peel_to_commit()?.id.into())
}

/// Where else the branch is checked out, in a worktree of its own.
pub(crate) fn other_worktree(
    local: &gix::Repository,
    branch: &BranchName,
) -> ChangeResult<Option<PathBuf>> {
    let name: FullName = branch.ref_name()?.into();
    let linked = local.worktrees()?;
    if linked.is_empty() {
        return Ok(None);
    }
    for other in local.worktrees_including_main()? {
        // One that was deleted without telling git is no reason to fail.
        let Ok(other) = other else { continue };
        let is_this = other.git_dir() == local.git_dir();
        if !is_this && other.head_name()? == Some(name.clone()) {
            let directory = other.workdir().unwrap_or(other.git_dir());
            return Ok(Some(directory.to_owned()));
        }
    }
    Ok(None)
}

pub(crate) fn refuse_other_worktree(
    local: &gix::Repository,
    branch: &BranchName,
) -> ChangeResult<()> {
    match other_worktree(local, branch)? {
        None => Ok(()),
        Some(work_dir) => Err(ChangeError::BranchInUse {
            branch: branch.clone(),
            work_dir,
        }),
    }
}
