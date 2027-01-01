use gitgrs_git::Location;
use notify::{Event, EventKind};
use std::{ffi::OsStr, path::Path};

/// Which parts of a repository have changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Change {
    /// The refs, what is checked out, or the configuration.
    pub refs: bool,
    /// The index, or the state of a merge.
    pub index: bool,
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
        }
    }

    pub(crate) const EVERYTHING: Self = Self {
        refs: true,
        index: true,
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
                index: false,
            },
            b"index" | b"MERGE_HEAD" | b"CHERRY_PICK_HEAD" | b"REVERT_HEAD" | b"MERGE_MSG" => {
                Self {
                    refs: false,
                    index: true,
                }
            }
            _ => Self { refs, index: false },
        }
    }
}

#[cfg(test)]
mod tests;
