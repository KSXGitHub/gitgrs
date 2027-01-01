//! Which of the fetched refs are for the current branch.

use bstr::{BStr, BString, ByteSlice};
use gitgrs_git::{RefName, RemoteName};
use gix::{
    Remote,
    config::section::is_trusted,
    refspec::{
        Instruction, MatchGroup, RefSpec, instruction::Fetch, match_group::Item, parse::Operation,
    },
    remote::Direction,
};

/// The refs that a fetch brings to be merged into the current branch.
pub(super) enum ToMerge {
    /// What the branch follows in the remote, as `branch.<name>.merge` has it.
    Followed(Vec<BString>),
    /// The ref of the first refspec, unless that one is a pattern.
    First,
    Nothing,
}

impl ToMerge {
    /// What git merges. A branch that follows another remote merges nothing, unless this
    /// remote has no refspec.
    pub(super) fn of(remote: &Remote<'_>, name: &RemoteName) -> Self {
        let repository = remote.repo();
        let Some(branch) = repository.head_name().ok().flatten() else {
            return Self::First;
        };
        let config = repository.config_snapshot();
        let values = |key| {
            let branch = Some(branch.shorten());
            let config = config.plumbing();
            config.strings_filter_by("branch", branch, key, is_trusted)
        };
        let (Some(names), Some(remotes)) = (values("merge"), values("remote")) else {
            return Self::First;
        };
        if remotes.last().is_some_and(|own| own == name.as_bstr()) {
            Self::Followed(names)
        } else if remote.refspecs(Direction::Fetch).is_empty() {
            Self::First
        } else {
            Self::Nothing
        }
    }

    /// What to fetch besides the refspecs of the remote, which do not name every ref that
    /// a branch can follow. Without any refspec, git fetches `HEAD`.
    pub(super) fn extra_refspecs(&self, remote: &Remote<'_>) -> Vec<RefSpec> {
        let refspecs = remote.refspecs(Direction::Fetch);
        let head = [BString::from("HEAD")];
        let names = match self {
            Self::Followed(names) => names.as_slice(),
            Self::First if refspecs.is_empty() => &head,
            Self::First | Self::Nothing => &[],
        };
        names
            .iter()
            .filter(|name| is_full(name.as_bstr()))
            .filter(|name| !covers(refspecs, name.as_bstr()))
            .filter_map(|name| gix::refspec::parse(name.as_bstr(), Operation::Fetch).ok())
            .map(|refspec| refspec.to_owned())
            .collect()
    }

    pub(super) fn is_followed(&self, name: &BStr) -> bool {
        match self {
            Self::Followed(names) => names.iter().any(|followed| followed == name),
            Self::First | Self::Nothing => false,
        }
    }
}

/// Whether this is the whole name of a ref. A value such as `refs/heads/a:refs/heads/b` is
/// none, and would write to a branch here if it were a refspec.
fn is_full(name: &BStr) -> bool {
    let is_whole = name == "HEAD" || name.starts_with(b"refs/");
    is_whole && RefName::new(name).is_ok()
}

/// Whether one of the refspecs brings a ref, if the remote has it.
fn covers(refspecs: &[RefSpec], name: &BStr) -> bool {
    let item = Item {
        full_ref_name: name,
        target: None,
        object: None,
    };
    let refspecs = refspecs.iter().map(RefSpec::to_ref);
    let outcome = MatchGroup::from_fetch_specs(refspecs).match_lhs([item].into_iter());
    !outcome.mappings.is_empty()
}

/// The ref that a refspec is for, unless it is for a pattern or leaves something out.
pub(super) fn only_source(refspec: &RefSpec) -> Option<&BStr> {
    match refspec.to_ref().instruction() {
        Instruction::Fetch(Fetch::Only { src } | Fetch::AndUpdate { src, .. }) => {
            Some(src).filter(|source| !source.contains(&b'*'))
        }
        _ => None,
    }
}

/// How soon git finds a ref when it looks for a name that may be short. Where several
/// refs have the name, it takes the one that it finds first.
pub(super) fn precedence(name: &BStr, found: &BStr) -> Option<usize> {
    ["", "refs/", "refs/tags/", "refs/heads/", "refs/remotes/"]
        .iter()
        .position(|prefix| {
            found
                .strip_prefix(prefix.as_bytes())
                .is_some_and(|rest| rest == name)
        })
}
