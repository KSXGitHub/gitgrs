//! Deciding how to carry out a transition, and finding what it would lose.

use super::{FileTarget, LocalChanges, Step, Transition, check, refuse_collisions};
use crate::{
    ChangeResult,
    content::{Content, Staged},
    error::{Collision, LocalChange},
    index::{entries_below, is_skipped, staged_entry},
    inspect::{FileState, Inspector},
    sparse,
    worktree::{Occupant, Worktree},
};
use gitgrs_git::RepoPath;
use gitgrs_worker::Cancel;
use gix::{
    AttributeStack,
    index::{
        Entry, State,
        entry::{Flags, Mode, Stat},
    },
    worktree::stack::state::ignore::Source,
};
use std::collections::{BTreeMap, BTreeSet};

/// What stands at a path before it is changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Before {
    Nothing,
    /// A file with the content that the index names.
    Unchanged {
        content: Content,
        stat: Stat,
    },
    /// A file with the content that the index names in memory, but not on disk.
    Captured {
        stat: Stat,
    },
    /// A file that the user wants replaced. Its content may exist nowhere else.
    Whatever,
}

#[derive(Debug)]
pub(super) struct Action {
    pub(super) path: RepoPath,
    pub(super) before: Before,
    pub(super) after: Option<Content>,
}

#[derive(Debug, Default)]
pub(super) struct Plan {
    /// Ignored files that are in the way.
    pub(super) evicted: BTreeSet<RepoPath>,
    /// In the order of the paths.
    pub(super) actions: Vec<Action>,
    pub(super) staged: BTreeMap<RepoPath, Staged>,
    /// New paths that the sparse checkout leaves out of the working directory.
    pub(super) skipped: Vec<RepoPath>,
}

pub(super) fn make_plan(
    repository: &gix::Repository,
    transition: Transition,
    index: &State,
    local_changes: LocalChanges,
    cancel: &Cancel,
) -> ChangeResult<Plan> {
    let worktree = Worktree::of(repository)?;
    let skipped = sparse::left_out(repository, new_paths(&transition.steps, index))?;
    let mut planner = Planner {
        inspector: Inspector::new(repository, &worktree, index)?,
        ignored: repository.excludes(index, None, Source::WorktreeThenIdMappingIfNotSkipped)?,
        worktree,
        index,
        steps: &transition.steps,
        local_changes,
        collisions: transition.collisions,
        plan: Plan::default(),
    };
    for (path, step) in &transition.steps {
        check(cancel)?;
        if !skipped.contains(path) {
            planner.add(path, *step)?;
        }
    }
    let Planner {
        collisions, plan, ..
    } = planner;
    refuse_collisions(collisions)?;
    let staged = transition
        .steps
        .into_iter()
        .filter_map(|(path, step)| Some((path, step.staged?)))
        .collect();
    Ok(Plan {
        staged,
        skipped: skipped.into_iter().collect(),
        ..plan
    })
}

/// The paths that the index gets to know by the steps.
fn new_paths<'steps>(
    steps: &'steps BTreeMap<RepoPath, Step>,
    index: &'steps State,
) -> impl Iterator<Item = (&'steps RepoPath, Mode)> {
    steps
        .iter()
        .filter_map(|(path, step)| match (step.file, step.staged) {
            (FileTarget::Content(content), Some(Staged::Content(_))) => Some((path, content.mode)),
            _ => None,
        })
        .filter(|(path, _)| index.entry_range(path.as_bstr()).is_none())
}

struct Planner<'run, 'repo> {
    worktree: Worktree,
    inspector: Inspector<'repo>,
    ignored: AttributeStack<'repo>,
    index: &'run State,
    steps: &'run BTreeMap<RepoPath, Step>,
    local_changes: LocalChanges,
    collisions: Vec<Collision>,
    plan: Plan,
}

impl Planner<'_, '_> {
    fn add(&mut self, path: &RepoPath, step: Step) -> ChangeResult<()> {
        let after = match step.file {
            FileTarget::Keep => return Ok(()),
            FileTarget::Nothing => None,
            FileTarget::Content(content) => Some(content),
        };
        if let Some(content) = after {
            self.worktree.check_name(path, content.mode)?;
        }
        let entry = staged_entry(self.index, path.as_bstr());
        let before = match entry {
            Some(entry) => self.tracked_file(path, entry, after)?,
            // The markers of a conflict are nothing to protect.
            None if self.is_known(path) => Some(self.expendable_file(path, None)?),
            None if after.is_none() => return self.expect_no_file(path),
            None => Some(Before::Nothing),
        };
        let Some(before) = before else {
            self.collide(path.clone(), LocalChange::Unstaged);
            return Ok(());
        };
        let is_conflict = matches!(step.staged, Some(Staged::Conflict(_)));
        // The user has to see a conflict, be it outside of the sparse checkout.
        let is_left_out = self.inspector.is_sparse && entry.is_some_and(is_skipped);
        if before == Before::Nothing && is_left_out && !is_conflict {
            return Ok(());
        }
        if let Some(content) = after {
            self.make_room(path, before, content)?;
        }
        self.plan.actions.push(Action {
            path: path.clone(),
            before,
            after,
        });
        Ok(())
    }

    fn expect_no_file(&mut self, path: &RepoPath) -> ChangeResult<()> {
        if matches!(self.worktree.occupant(path)?, Occupant::Entry(_))
            && !self.is_ignored(path, Mode::FILE)?
        {
            self.collide(path.clone(), LocalChange::Untracked);
        }
        Ok(())
    }

    fn collide(&mut self, path: RepoPath, change: LocalChange) {
        self.collisions.push(Collision { path, change });
    }

    /// What stands at a tracked path, unless the user changed it.
    fn tracked_file(
        &mut self,
        path: &RepoPath,
        entry: &Entry,
        after: Option<Content>,
    ) -> ChangeResult<Option<Before>> {
        if self.local_changes == LocalChanges::Overwrite
            && !self.is_kept_back(path, entry, after)?
        {
            return self.expendable_file(path, Some(entry)).map(Some);
        }
        let content = Content::from(entry);
        let is_captured = self.local_changes == LocalChanges::SetAside && !content.is_submodule();
        Ok(match self.inspector.file_state(path, entry, self.index)? {
            FileState::Missing => Some(Before::Nothing),
            FileState::Changed => None,
            FileState::Unchanged(stat) if is_captured => Some(Before::Captured { stat }),
            FileState::Unchanged(stat) => Some(Before::Unchanged { content, stat }),
        })
    }

    /// Whether the user marked the entry so that git sees no change of its file. Git
    /// puts no other version in the place of such a change, not even in a hard reset.
    fn is_kept_back(
        &self,
        path: &RepoPath,
        entry: &Entry,
        after: Option<Content>,
    ) -> ChangeResult<bool> {
        let is_marked =
            entry.flags.contains(Flags::ASSUME_VALID) || self.inspector.is_left_out(path, entry)?;
        Ok(is_marked && after != Some(entry.into()))
    }

    /// What stands at a path that the user gave up, as far as that can be told
    /// without reading the file.
    fn expendable_file(&self, path: &RepoPath, entry: Option<&Entry>) -> ChangeResult<Before> {
        let Occupant::Entry(metadata) = self.worktree.occupant(path)? else {
            return Ok(Before::Nothing);
        };
        let unchanged = entry.filter(|entry| {
            self.inspector
                .is_known_unchanged(&metadata, entry, self.index)
        });
        Ok(match unchanged {
            Some(entry) => Before::Unchanged {
                content: entry.into(),
                stat: Stat::from_fs(&metadata).unwrap_or_default(),
            },
            None => Before::Whatever,
        })
    }

    /// Whether the index has the path, be it with a conflict.
    fn is_known(&self, path: &RepoPath) -> bool {
        self.index.entry_range(path.as_bstr()).is_some()
    }

    /// Find what keeps `content` from being written at `path`.
    fn make_room(&mut self, path: &RepoPath, before: Before, content: Content) -> ChangeResult<()> {
        match self.worktree.occupant(path)? {
            Occupant::Nothing => {}
            Occupant::BehindObstacle(obstacle) => {
                let is_leaving = self.is_leaving(&obstacle);
                if !is_leaving {
                    self.evict(obstacle)?;
                }
            }
            Occupant::Directory if content.is_submodule() => {}
            Occupant::Directory => self.evict_directory(path)?,
            Occupant::Entry(_) if before == Before::Nothing && !self.is_respelled(path) => {
                self.evict(path.clone())?;
            }
            Occupant::Entry(_) => {}
        }
        Ok(())
    }

    /// Whether the steps delete the tracked file at `path`.
    fn is_leaving(&self, path: &RepoPath) -> bool {
        self.steps
            .get(path)
            .is_some_and(|step| step.file == FileTarget::Nothing)
            && self.is_known(path)
    }

    /// Whether the file at `path` is a tracked one under another capitalisation,
    /// which the steps delete.
    fn is_respelled(&self, path: &RepoPath) -> bool {
        self.worktree.capabilities.ignore_case
            && self.steps.keys().any(|other| {
                other != path
                    && other.as_bstr().eq_ignore_ascii_case(path.as_bstr())
                    && self.is_leaving(other)
            })
    }

    /// Let an ignored file go, as git does, and report any other.
    fn evict(&mut self, path: RepoPath) -> ChangeResult<()> {
        if self.is_known(&path) {
            self.collide(path, LocalChange::Staged);
        } else if self.is_ignored(&path, Mode::FILE)? {
            self.plan.evicted.insert(path);
        } else {
            self.collide(path, LocalChange::Untracked);
        }
        Ok(())
    }

    fn is_ignored(&mut self, path: &RepoPath, mode: Mode) -> ChangeResult<bool> {
        Ok(self
            .ignored
            .at_entry(path.as_bstr(), Some(mode))?
            .is_excluded())
    }

    /// Make sure that the steps empty a directory whose place a file takes.
    fn evict_directory(&mut self, directory: &RepoPath) -> ChangeResult<()> {
        let staying: Vec<RepoPath> = entries_below(self.index, directory)
            .iter()
            .map(|entry| RepoPath::from(entry.path(self.index)))
            .filter(|path| !self.is_leaving(path))
            .collect();
        for path in staying {
            self.collide(path, LocalChange::Staged);
        }
        let mut directories = vec![directory.clone()];
        while let Some(directory) = directories.pop() {
            for path in self.worktree.children(&directory)? {
                match self.worktree.occupant(&path)? {
                    Occupant::Directory if self.worktree.is_repository(&path)? => {
                        self.collide(path, LocalChange::Untracked);
                    }
                    Occupant::Directory => directories.push(path),
                    Occupant::Entry(_) if !self.is_leaving(&path) => self.evict(path)?,
                    _ => {}
                }
            }
        }
        Ok(())
    }
}
