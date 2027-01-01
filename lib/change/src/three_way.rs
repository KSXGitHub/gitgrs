//! Merging two trees that come from a common one, in memory.

use crate::{
    ChangeResult,
    content::{Content, Sides},
};
use bstr::BStr;
use gitgrs_git::{CommitId, RepoPath, TreeId};
use gix::{
    index::{State, entry::Stage},
    merge::{
        blob::builtin_driver::text::Labels,
        commit,
        tree::{Outcome, TreatAsUnresolved},
    },
};
use std::collections::BTreeMap;

/// What a merge makes of every file.
#[derive(Clone, Debug)]
pub(crate) struct Merged {
    /// Files with conflicts hold markers.
    pub(crate) tree: TreeId,
    pub(crate) is_clean: bool,
    /// The paths that the index has to hold unresolved.
    pub(crate) conflicts: BTreeMap<RepoPath, Sides>,
}

/// What the markers call the versions of a file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Names<'name> {
    /// Only shown where `merge.conflictStyle` asks for it.
    pub(crate) base: &'name str,
    pub(crate) ours: &'name str,
    pub(crate) theirs: &'name str,
}

impl<'name> Names<'name> {
    fn labels(self) -> Labels<'name> {
        Labels {
            ancestor: Some(self.base.into()),
            current: Some(self.ours.into()),
            other: Some(self.theirs.into()),
        }
    }
}

/// What git calls the side that is checked out.
pub(crate) const OURS: &str = "HEAD";

/// Merge two commits, whose common one is found or made up as git does. `name` is what the
/// markers call the second one.
pub(crate) fn merge_commits(
    local: &gix::Repository,
    ours: CommitId,
    theirs: CommitId,
    name: &BStr,
) -> ChangeResult<Merged> {
    let labels = Labels {
        // The library names it as git does.
        ancestor: None,
        current: Some(OURS.into()),
        other: Some(name),
    };
    let options = commit::Options::from(local.tree_merge_options()?);
    let outcome = local.merge_commits(ours.object_id(), theirs.object_id(), labels, options)?;
    collect(outcome.tree_merge)
}

/// Apply to `ours` what leads from `base` to `theirs`.
pub(crate) fn merge_trees(
    local: &gix::Repository,
    base: TreeId,
    ours: TreeId,
    theirs: TreeId,
    names: Names<'_>,
) -> ChangeResult<Merged> {
    let options = local.tree_merge_options()?;
    let [base, ours, theirs] = [base, ours, theirs].map(TreeId::object_id);
    collect(local.merge_trees(base, ours, theirs, names.labels(), options)?)
}

fn collect(mut outcome: Outcome<'_>) -> ChangeResult<Merged> {
    let as_git = TreatAsUnresolved::git();
    let is_clean = !outcome.has_unresolved_conflicts(as_git);
    let conflicts = if is_clean {
        BTreeMap::new()
    } else {
        conflicts(&outcome.index(as_git, None)?)
    };
    Ok(Merged {
        tree: outcome.tree.write()?.detach().into(),
        is_clean,
        conflicts,
    })
}

/// The unresolved paths of an index.
fn conflicts(index: &State) -> BTreeMap<RepoPath, Sides> {
    let mut conflicts: BTreeMap<RepoPath, Sides> = BTreeMap::new();
    for entry in index.entries() {
        if entry.stage() != Stage::Unconflicted {
            conflicts
                .entry(entry.path(index).into())
                .or_default()
                .add(entry.stage(), Content::from(entry));
        }
    }
    conflicts
}
