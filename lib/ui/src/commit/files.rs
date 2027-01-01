use crate::diff::Role;
use bstr::ByteSlice;
use gitgrs_git::{Conflict, FileChange, FileMode, FileVersion, RepoPath, Source, Status};
use std::sync::Arc;

/// A part of the list of changed files.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(super) enum Section {
    Staged,
    #[default]
    Unstaged,
    Untracked,
    /// Submodules whose own files have changed.
    Submodule,
}

/// Something for each section.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct PerSection<Value> {
    pub(super) staged: Value,
    pub(super) unstaged: Value,
    pub(super) untracked: Value,
    pub(super) submodule: Value,
}

/// A path in one of the sections.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Item {
    pub(super) path: RepoPath,
    pub(super) kind: ItemKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum ItemKind {
    File(Arc<FileChange>),
    Conflict {
        /// From our side of the merge to what the file holds now.
        change: Arc<FileChange>,
        role: Role,
    },
    /// A repository that is not a submodule.
    Nested,
    DirtySubmodule,
}

/// The changed files of each section, in the order in which they are shown.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Files {
    pub(super) lists: PerSection<Vec<Item>>,
    /// Whether there is a submodule at all, without which its section is left out.
    pub(super) has_submodules: bool,
}

impl Section {
    pub(super) const ALL: [Self; 4] = [
        Self::Staged,
        Self::Unstaged,
        Self::Untracked,
        Self::Submodule,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Staged => "Staged",
            Self::Unstaged => "Unstaged",
            Self::Untracked => "Untracked",
            Self::Submodule => "Submodule",
        }
    }

    /// What is said in the place of files when there are none.
    pub(super) fn emptiness(self) -> &'static str {
        match self {
            Self::Staged => "No staged files",
            Self::Unstaged => "No unstaged files",
            Self::Untracked => "No untracked files",
            Self::Submodule => "No dirty submodules",
        }
    }

    /// Whether the header can be selected, which stands for everything under it.
    pub(super) fn is_selectable(self) -> bool {
        matches!(self, Self::Staged | Self::Unstaged)
    }
}

impl<Value> PerSection<Value> {
    pub(super) fn get(&self, section: Section) -> &Value {
        match section {
            Section::Staged => &self.staged,
            Section::Unstaged => &self.unstaged,
            Section::Untracked => &self.untracked,
            Section::Submodule => &self.submodule,
        }
    }

    pub(super) fn map<To>(&self, change: impl Fn(&Value) -> To) -> PerSection<To> {
        PerSection {
            staged: change(&self.staged),
            unstaged: change(&self.unstaged),
            untracked: change(&self.untracked),
            submodule: change(&self.submodule),
        }
    }
}

impl Item {
    fn of_change(change: FileChange) -> Option<Self> {
        Some(Self {
            path: change.path()?.clone(),
            kind: ItemKind::File(Arc::new(change)),
        })
    }

    /// `is_present` tells whether the file is in the working directory.
    fn of_conflict(conflict: Conflict, is_present: bool) -> Self {
        let role = match (&conflict.ours, &conflict.theirs) {
            (Some(_), None) => Role::DeletedThere,
            (None, Some(_)) if conflict.base.is_some() => Role::DeletedHere,
            _ => Role::Shown,
        };
        let old = conflict.ours.or(conflict.base);
        let mode = old.as_ref().or(conflict.theirs.as_ref());
        let mode = mode.map(|version| version.mode);
        let new = FileVersion {
            path: conflict.path.clone(),
            mode: mode.unwrap_or(FileMode::Regular),
            source: Source::WorkDir,
        };
        let change = FileChange {
            old,
            new: is_present.then_some(new),
            is_copy: false,
        };
        Self {
            path: conflict.path,
            kind: ItemKind::Conflict {
                change: Arc::new(change),
                role,
            },
        }
    }

    /// What a diff can show of it.
    pub(super) fn change(&self) -> Option<&Arc<FileChange>> {
        match &self.kind {
            ItemKind::File(change) | ItemKind::Conflict { change, .. } => Some(change),
            ItemKind::Nested | ItemKind::DirtySubmodule => None,
        }
    }

    pub(super) fn is_submodule(&self) -> bool {
        let is_submodule = |version: &FileVersion| version.mode == FileMode::Submodule;
        match &self.kind {
            ItemKind::File(change) | ItemKind::Conflict { change, .. } => {
                let versions = [&change.old, &change.new];
                versions.into_iter().flatten().any(is_submodule)
            }
            ItemKind::Nested => false,
            ItemKind::DirtySubmodule => true,
        }
    }

    pub(super) fn is_conflict(&self) -> bool {
        matches!(self.kind, ItemKind::Conflict { .. })
    }

    /// Whether it is a file that the last change has not deleted.
    pub(super) fn is_file(&self) -> bool {
        let is_present = |change: &Arc<FileChange>| change.new.is_some();
        self.change().is_some_and(is_present) && !self.is_submodule()
    }
}

impl Files {
    /// Sort a status into the sections. `is_present` tells whether a file is in the working
    /// directory, and is asked about the files with conflicts alone.
    pub(super) fn new(
        status: Status,
        has_submodules: bool,
        is_present: impl Fn(&RepoPath) -> bool,
    ) -> Self {
        let files = |changes: Vec<FileChange>| changes.into_iter().filter_map(Item::of_change);
        let conflicts = status.conflicts.into_iter().map(|conflict| {
            let is_present = is_present(&conflict.path);
            Item::of_conflict(conflict, is_present)
        });
        let other = |paths: Vec<RepoPath>, kind: ItemKind| {
            let item = move |path| Item {
                path,
                kind: kind.clone(),
            };
            paths.into_iter().map(item)
        };
        let nested = other(status.nested_repositories, ItemKind::Nested);
        let dirty = other(status.dirty_submodules, ItemKind::DirtySubmodule);
        Self {
            lists: PerSection {
                staged: sorted(files(status.staged)),
                unstaged: sorted(files(status.unstaged).chain(conflicts)),
                untracked: sorted(files(status.untracked).chain(nested)),
                submodule: sorted(dirty),
            },
            has_submodules,
        }
    }

    /// The sections that are shown.
    pub(super) fn sections(&self) -> impl Iterator<Item = Section> + use<> {
        let has_submodules = self.has_submodules;
        let sections = Section::ALL.into_iter();
        sections.filter(move |section| *section != Section::Submodule || has_submodules)
    }

    /// Whether a stash would hold anything.
    pub(super) fn can_be_stashed(&self) -> bool {
        !(self.lists.staged.is_empty() && self.lists.unstaged.is_empty())
    }

    pub(super) fn has_conflicts(&self) -> bool {
        self.lists.unstaged.iter().any(Item::is_conflict)
    }

    pub(super) fn is_empty(&self) -> bool {
        let lists = &self.lists;
        Section::ALL
            .iter()
            .all(|section| lists.get(*section).is_empty())
    }
}

/// Paths are sorted as a reader would, whatever the case of their letters.
fn sorted(items: impl Iterator<Item = Item>) -> Vec<Item> {
    let mut items: Vec<Item> = items.collect();
    items.sort_by_cached_key(|item| (item.path.as_bstr().to_lowercase(), item.path.clone()));
    items
}
