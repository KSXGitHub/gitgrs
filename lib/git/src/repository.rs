use crate::{GitError, GitResult, TreeId};
use bstr::BString;
use gix::{ThreadSafeRepository, config::Source, create};
use std::{
    fmt, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// How many bytes of recently read objects each thread keeps.
const OBJECT_CACHE_BYTES: usize = 16 << 20;

/// An open repository. Cloning it is cheap and every thread takes its own handle
/// with [`Self::local`].
///
/// The configuration is the one that was read when it was opened, so a program
/// that has to see a change calls [`Self::reopen`].
#[derive(Clone)]
pub struct Repository(Arc<ThreadSafeRepository>);

impl fmt::Debug for Repository {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Repository({:?})", self.0.path())
    }
}

/// Where a repository is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Location {
    pub git_dir: PathBuf,
    /// The same as `git_dir`, except in a linked worktree.
    pub common_dir: PathBuf,
    /// Nothing for a bare repository.
    pub work_dir: Option<PathBuf>,
}

impl Location {
    /// The directory a user would call the repository.
    #[must_use]
    pub fn root(&self) -> &Path {
        self.work_dir.as_deref().unwrap_or(&self.git_dir)
    }

    /// The last component of [`Self::root`], or all of it for a root directory.
    #[must_use]
    pub fn name(&self) -> String {
        let root = self.root();
        root.file_name()
            .unwrap_or(root.as_os_str())
            .to_string_lossy()
            .into_owned()
    }
}

impl Repository {
    /// Open the repository that holds `path`, which is its root, its git
    /// directory, or anything below either.
    pub fn discover(path: &Path) -> GitResult<Self> {
        Self::new(ThreadSafeRepository::discover(path)?)
    }

    /// Open the repository at `path` itself.
    pub fn open(path: &Path) -> GitResult<Self> {
        Self::new(ThreadSafeRepository::open(path)?)
    }

    /// Create a repository with a working directory at `path`, along with any
    /// parent directory that is missing.
    pub fn init(path: &Path) -> GitResult<Self> {
        fs::create_dir_all(path).map_err(|source| GitError::File {
            path: path.to_owned(),
            source,
        })?;
        Self::new(ThreadSafeRepository::init(
            path,
            create::Kind::WithWorktree,
            create::Options::default(),
        )?)
    }

    fn new(repository: ThreadSafeRepository) -> GitResult<Self> {
        // The library keeps the paths it was given, and a program that outlives
        // a change of directory cannot use relative ones.
        let mut local = repository.to_thread_local();
        local.make_paths_absolute()?;
        Ok(Self(Arc::new(local.into_sync())))
    }

    /// Read the same repository again, with its current configuration.
    pub fn reopen(&self) -> GitResult<Self> {
        Self::open(self.0.path())
    }

    /// A handle for this thread. Making one is cheap, and one is worth keeping
    /// for the length of a job, because it caches the objects it reads.
    #[must_use]
    pub fn local(&self) -> gix::Repository {
        let mut local = self.0.to_thread_local();
        local.object_cache_size_if_unset(OBJECT_CACHE_BYTES);
        local
    }

    /// Say so if an operation failed because somebody has removed the repository.
    #[must_use]
    pub fn explain(&self, error: GitError) -> GitError {
        let git_dir = self.location().git_dir;
        if matches!(git_dir.try_exists(), Ok(false)) {
            GitError::Gone { git_dir }
        } else {
            error
        }
    }

    #[must_use]
    pub fn location(&self) -> Location {
        let local = self.0.to_thread_local();
        let common_dir = local.common_dir();
        Location {
            git_dir: local.git_dir().to_owned(),
            // A linked worktree spells it as a way up from its own directory.
            common_dir: fs::canonicalize(common_dir).unwrap_or_else(|_| common_dir.to_owned()),
            work_dir: local.workdir().map(Path::to_owned),
        }
    }

    /// The working directory, or [`GitError::Bare`].
    pub fn work_dir(&self) -> GitResult<PathBuf> {
        self.0.work_dir().map(Path::to_owned).ok_or(GitError::Bare)
    }

    /// The value of a configuration key such as `gitg.mainline`, as bytes.
    #[must_use]
    pub fn config_value(&self, key: &str) -> Option<BString> {
        self.local().config_snapshot().string(key)
    }

    /// The value of a key in the configuration file of the repository alone.
    #[must_use]
    pub fn local_config_value(&self, key: &str) -> Option<BString> {
        let local = self.local();
        let config = local.config_snapshot();
        let config = config.plumbing();
        config.string_filter(key, |file| file.source == Source::Local)
    }

    /// The value of a configuration key that holds a boolean.
    #[must_use]
    pub fn config_flag(&self, key: &str) -> Option<bool> {
        self.local().config_snapshot().boolean(key)
    }

    #[must_use]
    pub fn empty_tree(&self) -> TreeId {
        self.local().empty_tree().id.into()
    }
}

#[cfg(test)]
mod tests;
