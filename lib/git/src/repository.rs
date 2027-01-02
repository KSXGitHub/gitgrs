use crate::{GitError, GitResult, TreeId, check_format, person::clean_identities};
use bstr::BString;
use gix::{ThreadSafeRepository, config::Source, create, sec::Trust};
use std::{
    fmt, fs, io,
    path::{self, Component, Path, PathBuf},
    sync::Arc,
};

/// How many bytes of recently read objects each thread keeps.
const OBJECT_CACHE_BYTES: usize = 16 << 20;

/// What leads from a working directory to its repository.
const DOT_GIT: &str = ".git";

/// An open repository. Cloning it is cheap and every thread takes its own handle
/// with [`Self::local`].
///
/// The configuration is the one that was read when it was opened, so a program
/// that has to see a change calls [`Self::reopen`].
#[derive(Clone)]
pub struct Repository {
    shared: Arc<ThreadSafeRepository>,
    address: Arc<Path>,
    /// What takes the place of the working directory that the repository says.
    chosen_work_dir: Option<Arc<Path>>,
}

impl fmt::Debug for Repository {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Repository({:?})", self.shared.path())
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
        let (found, _) = gix::discover::upwards(&absolute(path)?)?;
        let (git_dir, work_dir) = found.into_repository_and_work_tree_directories();
        // A linked worktree that was deleted or moved away is still known to its git directory.
        let work_dir = work_dir.filter(|work_dir| work_dir.join(DOT_GIT).exists());
        Self::open(&work_dir.unwrap_or(git_dir))
    }

    /// Open the repository at `path` itself.
    pub fn open(path: &Path) -> GitResult<Self> {
        let path = absolute(path)?;
        Self::new(ThreadSafeRepository::open(&*path)?, &path)
    }

    /// Open the same repository with another working directory, as git does for
    /// `GIT_WORK_TREE`.
    pub fn with_work_dir(&self, work_dir: &Path) -> GitResult<Self> {
        let work_dir = fs::canonicalize(work_dir).map_err(at(work_dir))?;
        let mut local = self.shared.to_thread_local();
        local.set_workdir(work_dir.clone())?;
        Ok(Self {
            shared: Arc::new(local.into_sync()),
            address: Arc::clone(&self.address),
            chosen_work_dir: Some(work_dir.into()),
        })
    }

    /// The directory that [`Self::with_work_dir`] was given, if it was called.
    #[must_use]
    pub fn chosen_work_dir(&self) -> Option<&Path> {
        self.chosen_work_dir.as_deref()
    }

    /// Create a repository with a working directory at `path`, along with any
    /// parent directory that is missing.
    pub fn init(path: &Path) -> GitResult<Self> {
        fs::create_dir_all(path).map_err(at(path))?;
        let path = absolute(path)?;
        let created = ThreadSafeRepository::init(
            &*path,
            create::Kind::WithWorktree,
            create::Options::default(),
        )?;
        Self::new(created, &path)
    }

    fn new(repository: ThreadSafeRepository, path: &Path) -> GitResult<Self> {
        // The library keeps the paths it was given, and a program that outlives
        // a change of directory cannot use relative ones.
        let mut local = repository.to_thread_local();
        check_format(&local)?;
        local.make_paths_absolute()?;
        let is_inside = path.file_name() == Some(DOT_GIT.as_ref());
        let holder = path.parent().filter(|_| is_inside).unwrap_or(path);
        let address = match local.workdir() {
            // The path of one place can be spelled in many ways.
            Some(work_dir) if is_same(work_dir, holder) => work_dir.to_owned(),
            _ => path.to_owned(),
        };
        Ok(Self {
            shared: Arc::new(local.into_sync()),
            address: address.into(),
            chosen_work_dir: None,
        })
    }

    /// The path that leads to this repository with this working directory when it is opened.
    /// The configuration can put the working directory elsewhere, where nothing leads back to
    /// the repository, and a git directory does not say which working directory it is for.
    #[must_use]
    pub fn address(&self) -> &Path {
        &self.address
    }

    /// Read the same repository again, with its current configuration.
    pub fn reopen(&self) -> GitResult<Self> {
        let reopened = Self::open(&self.address)?;
        let reopened = match self.chosen_work_dir() {
            Some(work_dir) => reopened.with_work_dir(work_dir)?,
            None => reopened,
        };
        let git_dir = self.shared.path();
        if is_same(reopened.shared.path(), git_dir) {
            Ok(reopened)
        } else {
            // Another one has taken its place.
            Err(GitError::Gone {
                git_dir: git_dir.to_owned(),
            })
        }
    }

    /// A handle for this thread. Making one is cheap, and one is worth keeping
    /// for the length of a job, because it caches the objects it reads.
    #[must_use]
    pub fn local(&self) -> gix::Repository {
        let mut local = self.shared.to_thread_local();
        clean_identities(&mut local);
        local.object_cache_size_if_unset(OBJECT_CACHE_BYTES);
        local
    }

    /// Whether this user trusts the repository. The configuration and the hooks of one that
    /// belongs to somebody else are left out, until `safe.directory` names it.
    #[must_use]
    pub fn is_trusted(&self) -> bool {
        self.shared.to_thread_local().git_dir_trust() == Trust::Full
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
        let local = self.shared.to_thread_local();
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
        self.shared
            .work_dir()
            .map(Path::to_owned)
            .ok_or(GitError::Bare)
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

/// What failed with the file or the directory at a path.
fn at(path: &Path) -> impl FnOnce(io::Error) -> GitError {
    |source| GitError::File {
        path: path.to_owned(),
        source,
    }
}

/// The path from the root. The library panics over some of those that lead upwards.
fn absolute(path: &Path) -> GitResult<PathBuf> {
    let absolute = path::absolute(path).map_err(at(path))?;
    if absolute
        .components()
        .any(|part| part == Component::ParentDir)
    {
        return fs::canonicalize(path).map_err(at(path));
    }
    Ok(absolute)
}

fn is_same(one: &Path, other: &Path) -> bool {
    let both = (fs::canonicalize(one), fs::canonicalize(other));
    matches!(both, (Ok(one), Ok(other)) if one == other)
}

#[cfg(test)]
mod tests;
