use crate::{BlobId, CommitId, RepoPath};
use gix::objs::tree::EntryKind;

/// What a path that git tracks is.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum FileMode {
    Regular,
    Executable,
    Symlink,
    Submodule,
}

impl FileMode {
    /// `None` for a directory, which git does not track.
    pub(crate) fn of(kind: EntryKind) -> Option<Self> {
        match kind {
            EntryKind::Blob => Some(Self::Regular),
            EntryKind::BlobExecutable => Some(Self::Executable),
            EntryKind::Link => Some(Self::Symlink),
            EntryKind::Commit => Some(Self::Submodule),
            EntryKind::Tree => None,
        }
    }

    #[must_use]
    pub fn entry_kind(self) -> EntryKind {
        match self {
            Self::Regular => EntryKind::Blob,
            Self::Executable => EntryKind::BlobExecutable,
            Self::Symlink => EntryKind::Link,
            Self::Submodule => EntryKind::Commit,
        }
    }

    /// The digits by which git writes it.
    #[must_use]
    pub fn octal(self) -> &'static str {
        match self {
            Self::Regular => "100644",
            Self::Executable => "100755",
            Self::Symlink => "120000",
            Self::Submodule => "160000",
        }
    }

    /// Whether both are ordinary files, executable or not.
    fn is_alike(self, other: Self) -> bool {
        let is_file = |mode| matches!(mode, Self::Regular | Self::Executable);
        self == other || (is_file(self) && is_file(other))
    }
}

/// Where the content of a file is.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Source {
    Blob(BlobId),
    /// The commit that a submodule is at.
    Commit(CommitId),
    WorkDir,
}

/// A file at one point in time.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct FileVersion {
    pub path: RepoPath,
    pub mode: FileMode,
    pub source: Source,
}

impl FileVersion {
    /// `None` for a directory.
    pub(crate) fn tracked(
        path: impl Into<RepoPath>,
        kind: EntryKind,
        id: gix::ObjectId,
    ) -> Option<Self> {
        let mode = FileMode::of(kind)?;
        let source = match mode {
            FileMode::Submodule => Source::Commit(id.into()),
            FileMode::Regular | FileMode::Executable | FileMode::Symlink => Source::Blob(id.into()),
        };
        Some(Self {
            path: path.into(),
            mode,
            source,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ChangeKind {
    Added,
    Deleted,
    Modified,
    Renamed,
    /// From a file to a link, for example.
    TypeChanged,
}

/// A file before and after. At least one of the two is present.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct FileChange {
    pub old: Option<FileVersion>,
    pub new: Option<FileVersion>,
    /// The old file is still there.
    pub is_copy: bool,
}

impl FileChange {
    /// The path it has now, or the one it had if it is gone.
    #[must_use]
    pub fn path(&self) -> Option<&RepoPath> {
        let version = self.new.as_ref().or(self.old.as_ref());
        version.map(|version| &version.path)
    }

    /// The path it had, if that is another one.
    #[must_use]
    pub fn renamed_from(&self) -> Option<&RepoPath> {
        let (old, new) = (self.old.as_ref()?, self.new.as_ref()?);
        (old.path != new.path).then_some(&old.path)
    }

    #[must_use]
    pub fn kind(&self) -> ChangeKind {
        match (&self.old, &self.new) {
            (None, _) => ChangeKind::Added,
            (Some(_), None) => ChangeKind::Deleted,
            (Some(old), Some(new)) if !old.mode.is_alike(new.mode) => ChangeKind::TypeChanged,
            (Some(old), Some(new)) if old.path != new.path => ChangeKind::Renamed,
            (Some(_), Some(_)) => ChangeKind::Modified,
        }
    }

    /// The modes before and after, if they differ.
    #[must_use]
    pub fn mode_change(&self) -> Option<(FileMode, FileMode)> {
        let (old, new) = (self.old.as_ref()?.mode, self.new.as_ref()?.mode);
        (old != new).then_some((old, new))
    }
}

#[cfg(test)]
mod tests;
