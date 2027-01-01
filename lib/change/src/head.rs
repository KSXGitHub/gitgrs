//! `HEAD`: which branch or commit is checked out.

use crate::{ChangeError, ChangeResult, reflog, refs::LOCK_PATIENCE};
use bstr::{BString, ByteSlice};
use gitgrs_git::{BranchName, CommitId, GitError, RefName, TreeId};
use gix::{actor::Signature, lock};
use std::{io::Write, path::PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Head {
    /// The branch has no commit yet.
    Unborn(RefName),
    Branch {
        name: RefName,
        commit: CommitId,
    },
    Detached(CommitId),
}

impl Head {
    pub(crate) fn read(local: &gix::Repository) -> ChangeResult<Self> {
        let mut head = local.head()?;
        let name = head.referent_name().map(RefName::from);
        if head.is_unborn()
            && let Some(name) = name
        {
            return Ok(Self::Unborn(name));
        }
        let commit = CommitId::from(head.peel_to_commit()?.id);
        Ok(match name {
            Some(name) => Self::Branch { name, commit },
            None => Self::Detached(commit),
        })
    }

    pub(crate) fn commit(&self) -> Option<CommitId> {
        match self {
            Self::Unborn(_) => None,
            Self::Branch { commit, .. } | Self::Detached(commit) => Some(*commit),
        }
    }

    /// The branch that a commit would move, if there is one.
    pub(crate) fn ref_name(&self) -> Option<&RefName> {
        match self {
            Self::Unborn(name) | Self::Branch { name, .. } => Some(name),
            Self::Detached(_) => None,
        }
    }

    pub(crate) fn is_on(&self, branch: &BranchName) -> bool {
        self.ref_name()
            .is_some_and(|name| name.branch().as_ref() == Some(branch))
    }

    /// The tree that is checked out, which is empty before the first commit.
    pub(crate) fn tree(&self, local: &gix::Repository) -> ChangeResult<TreeId> {
        match self.commit() {
            Some(commit) => tree_of(local, commit),
            None => Ok(local.empty_tree().id.into()),
        }
    }

    /// How a log names it.
    fn described(&self) -> BString {
        match self {
            Self::Detached(commit) => commit.to_string().into(),
            Self::Unborn(name) | Self::Branch { name, .. } => name.short().to_owned(),
        }
    }
}

pub(crate) fn tree_of(local: &gix::Repository, commit: CommitId) -> ChangeResult<TreeId> {
    let commit = local
        .find_object(commit.object_id())?
        .try_into_commit()
        .map_err(GitError::from)
        .map_err(ChangeError::Git)?;
    Ok(commit.tree_id()?.detach().into())
}

/// What a file says that points at a reference, whose name may not be UTF-8.
fn pointer_to(name: &RefName) -> Vec<u8> {
    [b"ref: ", name.as_bstr().as_bytes(), b"\n"].concat()
}

/// `HEAD` locked, so that no other program moves it before this one does.
pub(crate) struct LockedHead {
    lock: lock::File,
    path: PathBuf,
    /// What it was when it was locked.
    pub(crate) current: Head,
}

/// Where `HEAD` goes.
pub(crate) struct Destination {
    /// Nothing to detach it.
    pub(crate) branch: Option<BranchName>,
    pub(crate) commit: CommitId,
}

impl LockedHead {
    pub(crate) fn acquire(local: &gix::Repository) -> ChangeResult<Self> {
        let path = local.git_dir().join("HEAD");
        let lock = lock::File::acquire(
            &path,
            LOCK_PATIENCE,
            None,
            local.refs.shared_repository_permissions,
            None,
        )?;
        Ok(Self {
            lock,
            path,
            current: Head::read(local)?,
        })
    }

    /// Follow the branch that `HEAD` is on to its new name.
    pub(crate) fn follow_rename(
        mut self,
        local: &gix::Repository,
        to: &RefName,
        author: &Signature,
    ) -> ChangeResult<()> {
        self.write(&pointer_to(to))?;
        if let Head::Branch { name, commit } = &self.current {
            let message = [
                b"Branch: renamed ",
                name.as_bstr().as_bytes(),
                b" to ",
                to.as_bstr(),
            ]
            .concat();
            reflog::append_to_head(local, author, Some(*commit), *commit, &message)?;
        }
        self.commit()
    }

    fn write(&mut self, content: &[u8]) -> ChangeResult<()> {
        self.lock
            .write_all(content)
            .map_err(ChangeError::file(&self.path))
    }

    fn commit(self) -> ChangeResult<()> {
        self.lock
            .commit()
            .map_err(|error| ChangeError::file(&self.path)(error.error))?;
        Ok(())
    }

    /// Point `HEAD` at a branch or a commit, and record it as a checkout.
    pub(crate) fn switch(
        mut self,
        local: &gix::Repository,
        destination: &Destination,
        author: &Signature,
    ) -> ChangeResult<()> {
        let commit = destination.commit;
        let (content, name) = match &destination.branch {
            Some(branch) => (pointer_to(&branch.ref_name()?), branch.as_bstr().to_owned()),
            None => (format!("{commit}\n").into(), commit.to_string().into()),
        };
        self.write(&content)?;
        let from = self.current.described();
        let message = [b"checkout: moving from ", from.as_bytes(), b" to ", &name].concat();
        reflog::append_to_head(local, author, self.current.commit(), commit, &message)?;
        self.commit()
    }
}
