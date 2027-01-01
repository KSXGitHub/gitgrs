use crate::repository::Opened;
use gitgrs_custom_action::{Scope, Values};
use gitgrs_git::{CommitId, RefName};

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
                let remote = opened.split_remote(name);
                let remote = remote
                    .as_ref()
                    .map(|(remote, branch)| (remote.as_bstr(), branch.as_bstr()));
                Values::of_ref(name, remote)
            }
        }
    }
}
