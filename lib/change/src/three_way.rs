//! Merging two trees that come from a common one, in memory.

use crate::{
    ChangeResult,
    content::{Content, Sides},
};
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

/// What the markers call the two sides.
pub(crate) fn labels<'name>(ours: &'name str, theirs: &'name str) -> Labels<'name> {
    Labels {
        // Only shown where `merge.conflictStyle` asks for it.
        ancestor: Some("base".into()),
        current: Some(ours.into()),
        other: Some(theirs.into()),
    }
}

pub(crate) fn plain_labels() -> Labels<'static> {
    labels("ours", "theirs")
}

/// Merge two commits, whose common one is found or made up as git does.
pub(crate) fn merge_commits(
    local: &gix::Repository,
    ours: CommitId,
    theirs: CommitId,
) -> ChangeResult<Merged> {
    let options = commit::Options::from(local.tree_merge_options()?);
    let outcome = local.merge_commits(
        ours.object_id(),
        theirs.object_id(),
        plain_labels(),
        options,
    )?;
    collect(outcome.tree_merge)
}

/// Apply to `ours` what leads from `base` to `theirs`.
pub(crate) fn merge_trees(
    local: &gix::Repository,
    base: TreeId,
    ours: TreeId,
    theirs: TreeId,
    labels: Labels<'_>,
) -> ChangeResult<Merged> {
    let options = local.tree_merge_options()?;
    let [base, ours, theirs] = [base, ours, theirs].map(TreeId::object_id);
    collect(local.merge_trees(base, ours, theirs, labels, options)?)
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
