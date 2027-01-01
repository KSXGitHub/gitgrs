use super::list::{self, drop_stash};
use crate::{
    ChangeError, ChangeResult,
    conflict::describe,
    content::{Content, Staged},
    error::{Collision, LocalChange},
    head::tree_of,
    index::LockedIndex,
    staging::displace,
    three_way::{Merged, Names, merge_trees},
    transition::{
        FileTarget, LocalChanges, Step, Transition, TreeChange, refuse_collisions, tree_changes,
    },
    tree::write_tree,
    worktree::{FsEdit, Occupant, Worktree},
};
use gitgrs_git::{Conflict, RepoPath, Repository, Stash, TreeId};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StashOutcome {
    Restored {
        /// Whether what was staged then is staged again. If not, something else is
        /// staged now that cannot be joined with it, and all changes of files that
        /// the index has are unstaged.
        is_index_restored: bool,
    },
    /// The files have conflict markers, and the stash stays on the list. They are in
    /// the order of the paths.
    Conflicts(Vec<Conflict>),
}

/// Make the changes of a stash again, and keep it on the list.
///
/// It fails with [`ChangeError::Collisions`] if it would overwrite local changes that
/// are not staged.
pub fn apply_stash(
    repository: &Repository,
    stash: &Stash,
    cancel: &Cancel,
) -> ChangeResult<StashOutcome> {
    apply_stash_on::<Host>(repository, stash, cancel)
}

pub(crate) fn apply_stash_on<Sys: FsEdit>(
    repository: &Repository,
    stash: &Stash,
    cancel: &Cancel,
) -> ChangeResult<StashOutcome> {
    let local = repository.local();
    list::check(&local, stash)?;
    let stashed = StashTrees::read(repository, &local, stash)?;
    let index = LockedIndex::acquire(&local)?;
    let restoration = Restoration {
        local: &local,
        untracked: stashed.untracked_steps(&local)?,
        ours: write_tree(&local, index.state())?,
        stashed,
    };
    let merged = restoration.merge(restoration.stashed.files)?;
    if merged.is_clean {
        restoration.make_changes::<Sys>(merged.tree, index, cancel)
    } else {
        restoration.write_conflicts::<Sys>(&merged, index, cancel)
    }
}

/// A stash on its way back.
struct Restoration<'run> {
    local: &'run gix::Repository,
    stashed: StashTrees,
    untracked: Vec<(RepoPath, Step)>,
    /// What the index holds now.
    ours: TreeId,
}

impl Restoration<'_> {
    /// Join what was changed from the commit of then to `theirs` with what is staged.
    fn merge(&self, theirs: TreeId) -> ChangeResult<Merged> {
        let names = Names {
            base: "Stash base",
            ours: "Updated upstream",
            theirs: "Stashed changes",
        };
        merge_trees(self.local, self.stashed.base, self.ours, theirs, names)
    }

    fn write_conflicts<Sys: FsEdit>(
        self,
        merged: &Merged,
        index: LockedIndex,
        cancel: &Cancel,
    ) -> ChangeResult<StashOutcome> {
        let mut transition = Transition::to_merged(self.local, self.ours, merged, &index)?;
        transition.extend(self.untracked);
        transition
            .apply::<Sys>(self.local, index, LocalChanges::Protect, cancel)?
            .commit::<Sys>()?;
        Ok(StashOutcome::Conflicts(describe(merged)))
    }

    fn make_changes<Sys: FsEdit>(
        self,
        tree: TreeId,
        index: LockedIndex,
        cancel: &Cancel,
    ) -> ChangeResult<StashOutcome> {
        let files = tree_changes(self.local, self.ours, tree)?;
        let then_staged = self.merge(self.stashed.index)?;
        let mut staged: BTreeMap<RepoPath, Staged> = if then_staged.is_clean {
            tree_changes(self.local, self.ours, then_staged.tree)?
                .into_iter()
                .map(|(path, change)| (path, Staged::of(change.new)))
                .collect()
        } else {
            // Files that the index does not have would look untracked otherwise.
            files.iter().filter_map(added).collect()
        };
        displace(index.state(), &mut staged);
        let mut steps = join(files, &staged);
        steps.extend(self.untracked);
        let mut applied = Transition::from(steps).apply::<Sys>(
            self.local,
            index,
            LocalChanges::Protect,
            cancel,
        )?;
        if let Err(cause) = applied.index_mut().refresh(self.local, staged.keys()) {
            return Err(applied.roll_back::<Sys>(cause));
        }
        applied.commit::<Sys>()?;
        Ok(StashOutcome::Restored {
            is_index_restored: then_staged.is_clean,
        })
    }
}

/// Make the changes of a stash again, and take it off the list if there is no
/// conflict.
///
/// It fails as [`apply_stash`] does. If it is only the list that cannot be changed,
/// the changes are made all the same.
pub fn pop_stash(
    repository: &Repository,
    stash: &Stash,
    cancel: &Cancel,
) -> ChangeResult<StashOutcome> {
    let outcome = apply_stash(repository, stash, cancel)?;
    if let StashOutcome::Restored { .. } = outcome {
        drop_stash(repository, stash)?;
    }
    Ok(outcome)
}

fn added((path, change): (&RepoPath, &TreeChange)) -> Option<(RepoPath, Staged)> {
    match change {
        TreeChange {
            old: None,
            new: Some(content),
        } => Some((path.clone(), Staged::Content(*content))),
        _ => None,
    }
}

/// The steps that change files and the index independently of each other.
fn join(
    files: BTreeMap<RepoPath, TreeChange>,
    staged: &BTreeMap<RepoPath, Staged>,
) -> BTreeMap<RepoPath, Step> {
    let only_staged = staged.iter().map(|(path, staged)| {
        let step = Step {
            file: FileTarget::Keep,
            staged: Some(*staged),
        };
        (path.clone(), step)
    });
    let mut steps: BTreeMap<_, _> = only_staged.collect();
    for (path, change) in files {
        let step = Step {
            file: FileTarget::of(change.new),
            staged: staged.get(&path).copied(),
        };
        steps.insert(path, step);
    }
    steps
}

/// What a stash holds.
struct StashTrees {
    /// What was checked out.
    base: TreeId,
    index: TreeId,
    files: TreeId,
    /// Only `git stash --include-untracked` saves it.
    untracked: Option<TreeId>,
}

impl StashTrees {
    fn read(repository: &Repository, local: &gix::Repository, stash: &Stash) -> ChangeResult<Self> {
        let parents = repository.commit(stash.commit)?.parents;
        let (base, index, untracked) = match parents.as_slice() {
            [base, index] => (base, index, None),
            [base, index, untracked] => (base, index, Some(untracked)),
            _ => return Err(ChangeError::NoSuchStash(stash.index)),
        };
        Ok(Self {
            base: tree_of(local, *base)?,
            index: tree_of(local, *index)?,
            files: tree_of(local, stash.commit)?,
            untracked: untracked
                .map(|commit| tree_of(local, *commit))
                .transpose()?,
        })
    }

    /// The steps that write the untracked files, none of which may exist, not even
    /// ignored.
    fn untracked_steps(&self, local: &gix::Repository) -> ChangeResult<Vec<(RepoPath, Step)>> {
        let Some(untracked) = self.untracked else {
            return Ok(Vec::new());
        };
        let worktree = Worktree::of(local)?;
        let files = local.index_from_tree(&untracked.object_id())?;
        let mut steps = Vec::new();
        let mut collisions = Vec::new();
        for entry in files.entries() {
            let path = RepoPath::from(entry.path(&files));
            if let Occupant::Entry(_) = worktree.occupant(&path)? {
                collisions.push(Collision {
                    path,
                    change: LocalChange::Untracked,
                });
                continue;
            }
            let step = Step {
                file: FileTarget::Content(Content::from(entry)),
                staged: None,
            };
            steps.push((path, step));
        }
        refuse_collisions(collisions)?;
        Ok(steps)
    }
}
