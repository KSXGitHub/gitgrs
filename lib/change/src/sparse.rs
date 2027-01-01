//! A sparse checkout, which keeps some tracked files out of the working
//! directory.

use crate::{ChangeError, ChangeResult};
use gitgrs_git::RepoPath;
use gix::{
    glob::pattern::Case,
    index::{
        State,
        entry::{Flags, Mode, Stat},
    },
    worktree::sparse,
};
use std::collections::BTreeSet;

/// Whether the patterns of a sparse checkout decide which files there are.
pub(crate) fn is_enabled(repository: &gix::Repository) -> bool {
    flag(repository, "core.sparseCheckout")
}

fn flag(repository: &gix::Repository, key: &str) -> bool {
    let config = repository.config_snapshot();
    config.boolean(key).unwrap_or_default()
}

/// Those of the paths that the patterns of a sparse checkout leave out.
pub(crate) fn left_out<'path>(
    repository: &gix::Repository,
    paths: impl Iterator<Item = (&'path RepoPath, Mode)>,
) -> ChangeResult<BTreeSet<RepoPath>> {
    if !is_enabled(repository) {
        return Ok(BTreeSet::new());
    }
    let source = repository.git_dir().join("info/sparse-checkout");
    let patterns =
        sparse::read_patterns(repository.git_dir()).map_err(ChangeError::file(&source))?;
    let Some(patterns) = patterns else {
        return Ok(BTreeSet::new());
    };
    let null = repository.object_hash().null();
    let mut index = State::new(repository.object_hash());
    for (path, mode) in paths {
        index.dangerously_push_entry(Stat::default(), null, Flags::empty(), mode, path.as_bstr());
    }
    let case = if repository.filesystem_options()?.ignore_case {
        Case::Fold
    } else {
        Case::Sensitive
    };
    sparse::apply_patterns(
        &mut index,
        &patterns,
        &source,
        flag(repository, "core.sparseCheckoutCone"),
        case,
    )?;
    Ok(index
        .entries()
        .iter()
        .filter(|entry| entry.flags.contains(Flags::SKIP_WORKTREE))
        .map(|entry| RepoPath::from(entry.path(&index)))
        .collect())
}
