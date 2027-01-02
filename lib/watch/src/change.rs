use gitgrs_git::Location;
use notify::{Event, EventKind, event::ModifyKind};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// Which parts of a repository have changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Change {
    /// The refs, what is checked out, or the configuration.
    pub refs: bool,
    /// The index, or the state of a merge.
    pub index: bool,
    /// A directory that is watched is gone. What takes its place is not watched.
    pub is_lost: bool,
}

impl Change {
    #[must_use]
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    #[must_use]
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            refs: self.refs || other.refs,
            index: self.index || other.index,
            is_lost: self.is_lost || other.is_lost,
        }
    }

    pub(crate) const EVERYTHING: Self = Self {
        refs: true,
        index: true,
        is_lost: false,
    };

    pub(crate) fn of(event: notify::Result<Event>, location: &Location) -> Self {
        let Ok(event) = event else {
            // Something has been missed.
            return Self::EVERYTHING;
        };
        if event.need_rescan() {
            return Self::EVERYTHING;
        }
        if matches!(event.kind, EventKind::Access(_)) {
            return Self::default();
        }
        let is_removal = matches!(
            event.kind,
            EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)),
        );
        let roots = watched_roots(location);
        if is_removal && event.paths.iter().any(|path| roots.contains(path)) {
            return Self {
                is_lost: true,
                ..Self::EVERYTHING
            };
        }
        let changes = event.paths.iter().map(|path| Self::at(path, location));
        changes.fold(Self::default(), Self::and)
    }

    /// What it means that the file at `path` is another one.
    fn at(path: &Path, location: &Location) -> Self {
        if path.extension() == Some(OsStr::new("lock")) {
            return Self::default();
        }
        let roots = [&location.git_dir, &location.common_dir];
        let mut inside = roots.iter().filter_map(|root| path.strip_prefix(root).ok());
        let Some(inside) = inside.next() else {
            return Self::default();
        };
        let refs = inside.starts_with("refs");
        match inside.as_os_str().as_encoded_bytes() {
            b"HEAD" => Self::EVERYTHING,
            b"packed-refs" | b"config" | b"config.worktree" | b"shallow" => Self {
                refs: true,
                ..Self::default()
            },
            b"index" | b"MERGE_HEAD" | b"CHERRY_PICK_HEAD" | b"REVERT_HEAD" | b"MERGE_MSG" => {
                Self {
                    index: true,
                    ..Self::default()
                }
            }
            _ => Self {
                refs,
                ..Self::default()
            },
        }
    }
}

/// The directories that hold what this crate looks at: the git directory of the worktree, that
/// of the repository, and the refs of each.
pub(crate) fn watched_roots(location: &Location) -> [PathBuf; 4] {
    let Location {
        common_dir,
        git_dir,
        ..
    } = location;
    [
        common_dir.clone(),
        git_dir.clone(),
        common_dir.join("refs"),
        git_dir.join("refs"),
    ]
}

#[cfg(test)]
mod tests;
