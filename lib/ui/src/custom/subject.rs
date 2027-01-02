use crate::repository::Opened;
use gitgrs_custom_action::{Scope, Values};
use gitgrs_git::{BranchName, CommitId, RefName, RemoteRef};

/// What an action is about.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Subject {
    Repository,
    Ref(RefName),
    Commit(CommitId),
}

impl Subject {
    pub(crate) fn scope(&self) -> Scope {
        match self {
            Self::Repository => Scope::Global,
            Self::Ref(_) => Scope::Reference,
            Self::Commit(_) => Scope::Commits,
        }
    }

    pub(super) fn values(&self, opened: &Opened) -> Values {
        match self {
            Self::Repository => Values::default(),
            Self::Commit(commit) => Values::of_commit(*commit),
            Self::Ref(name) => {
                let origin = opened.snapshot.tracking.origin(name).ok();
                let branch = origin.as_ref().and_then(|origin| origin.name.branch());
                let remote = origin.as_ref().map(|RemoteRef { remote, name }| {
                    let branch = branch.as_ref().map(BranchName::as_bstr);
                    (remote.as_bstr(), branch.unwrap_or(name.as_bstr()))
                });
                Values::of_ref(name, remote)
            }
        }
    }
}
