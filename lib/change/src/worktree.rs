//! The files of the working directory, reached without following a symbolic link
//! that stands where a directory belongs.

use crate::{ChangeError, ChangeResult};
use bstr::ByteSlice;
use gitgrs_git::{GitError, RepoPath, open_regular_file};
use gitgrs_host::{FsCreateDir, FsOpen, FsRemoveDir, FsRemoveFile, FsRename, FsSymlink, IoCopy};
use gix::{
    index::{entry::Mode, fs::Metadata},
    validate::path::component,
};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    iter,
    marker::PhantomData,
    os::unix::{ffi::OsStringExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
};

/// What stands at a path.
pub(crate) enum Occupant {
    Nothing,
    /// A parent of the path is no directory, so the path cannot exist.
    BehindObstacle(RepoPath),
    Directory,
    /// A regular file, a symbolic link, or something that git cannot hold.
    Entry(Metadata),
}

/// What the configuration says the file system can do.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Capabilities {
    pub(crate) symlink: bool,
    pub(crate) executable_bit: bool,
    pub(crate) ignore_case: bool,
}

/// What changing the working directory needs of the system.
pub(crate) trait FsEdit:
    FsCreateDir + FsOpen + FsRemoveDir + FsRemoveFile + FsRename + FsSymlink + IoCopy
{
}

impl<Sys> FsEdit for Sys where
    Sys: FsCreateDir + FsOpen + FsRemoveDir + FsRemoveFile + FsRename + FsSymlink + IoCopy
{
}

#[derive(Clone, Debug)]
pub(crate) struct Worktree {
    root: PathBuf,
    pub(crate) capabilities: Capabilities,
    protection: component::Options,
}

/// The paths of the directories that hold `path`, from the root down.
pub(crate) fn parents(path: &RepoPath) -> impl Iterator<Item = RepoPath> {
    let bytes = path.as_bstr();
    bytes
        .find_iter(b"/")
        .filter_map(|end| bytes.get(..end))
        .map(RepoPath::from)
}

/// Whether the system says that a path cannot exist, rather than that it cannot
/// be read.
fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory,
    )
}

impl Worktree {
    pub(crate) fn of(repository: &gix::Repository) -> ChangeResult<Self> {
        let config = repository.config_snapshot();
        let flag = |key: &str, default: bool| config.boolean(key).unwrap_or(default);
        let options = repository.filesystem_options()?;
        Ok(Self {
            root: repository.workdir().ok_or(GitError::Bare)?.to_owned(),
            capabilities: Capabilities {
                symlink: options.symlink,
                executable_bit: options.executable_bit,
                ignore_case: options.ignore_case,
            },
            protection: component::Options {
                protect_windows: flag("gitoxide.core.protectWindows", cfg!(windows)),
                protect_hfs: flag("core.protectHFS", cfg!(target_os = "macos")),
                protect_ntfs: flag("core.protectNTFS", true),
            },
        })
    }

    pub(crate) fn absolute(&self, path: &RepoPath) -> PathBuf {
        self.root.join(path.as_path())
    }

    /// Refuse a path that leaves the working directory or names a git directory,
    /// which a crafted tree can hold.
    pub(crate) fn check_name(&self, path: &RepoPath, mode: Mode) -> ChangeResult<()> {
        let leaf = (mode == Mode::SYMLINK).then_some(component::Mode::Symlink);
        let mut components = path.as_bstr().split_str("/").peekable();
        while let Some(name) = components.next() {
            let mode = leaf.filter(|_| components.peek().is_none());
            gix::validate::path::component(name.as_bstr(), mode, self.protection)
                .map_err(|_| ChangeError::ForbiddenPath(path.clone()))?;
        }
        Ok(())
    }

    pub(crate) fn occupant(&self, path: &RepoPath) -> ChangeResult<Occupant> {
        for parent in parents(path) {
            match self.metadata(&parent)? {
                None => return Ok(Occupant::Nothing),
                Some(metadata) if metadata.is_dir() => {}
                Some(_) => return Ok(Occupant::BehindObstacle(parent)),
            }
        }
        Ok(match self.metadata(path)? {
            None => Occupant::Nothing,
            Some(metadata) if metadata.is_dir() => Occupant::Directory,
            Some(metadata) => Occupant::Entry(metadata),
        })
    }

    fn metadata(&self, path: &RepoPath) -> ChangeResult<Option<Metadata>> {
        let absolute = self.absolute(path);
        match Metadata::from_path_no_follow(&absolute) {
            Ok(metadata) => Ok(Some(metadata)),
            Err(error) if is_absent(&error) => Ok(None),
            Err(error) => Err(ChangeError::file(absolute)(error)),
        }
    }

    /// Whether a path is a directory with a repository of its own.
    pub(crate) fn is_repository(&self, path: &RepoPath) -> ChangeResult<bool> {
        let mut git_directory = path.as_bstr().to_owned();
        git_directory.extend_from_slice(b"/.git");
        Ok(matches!(
            self.occupant(&git_directory.into())?,
            Occupant::Directory | Occupant::Entry(_),
        ))
    }

    /// The bytes of a file, or the destination of a symbolic link.
    pub(crate) fn read(&self, path: &RepoPath, metadata: &Metadata) -> ChangeResult<Vec<u8>> {
        let absolute = self.absolute(path);
        if metadata.is_symlink() {
            return fs::read_link(&absolute)
                .map(PathBuf::into_os_string)
                .map(OsString::into_vec)
                .map_err(ChangeError::file(&absolute));
        }
        let mut bytes = Vec::new();
        open_regular_file(&absolute)?
            .read_to_end(&mut bytes)
            .map_err(ChangeError::file(&absolute))?;
        Ok(bytes)
    }

    /// The names in a directory, as paths of the repository.
    pub(crate) fn children(&self, directory: &RepoPath) -> ChangeResult<Vec<RepoPath>> {
        let absolute = self.absolute(directory);
        let names: io::Result<Vec<_>> = fs::read_dir(&absolute)
            .map(|entries| entries.map(|entry| Ok(entry?.file_name())))
            .and_then(Iterator::collect);
        Ok(names
            .map_err(ChangeError::file(&absolute))?
            .into_iter()
            .map(|name| {
                let mut path = directory.as_bstr().to_owned();
                path.push(b'/');
                path.extend_from_slice(name.as_encoded_bytes());
                RepoPath::from(path)
            })
            .collect())
    }

    /// Delete a file or a symbolic link, and every directory that is empty
    /// without it. Nothing at the path is no error.
    pub(crate) fn remove<Sys>(&self, path: &RepoPath) -> ChangeResult<()>
    where
        Sys: FsRemoveDir + FsRemoveFile,
    {
        match self.occupant(path)? {
            Occupant::BehindObstacle(_) | Occupant::Directory => return Ok(()),
            Occupant::Nothing => {}
            Occupant::Entry(_) => {
                let absolute = self.absolute(path);
                Sys::remove_file(&absolute).map_err(ChangeError::file(&absolute))?;
            }
        }
        self.prune_parents::<Sys>(path);
        Ok(())
    }

    /// Give a file a new name in its directory, and return the new path.
    pub(crate) fn set_aside<Sys>(&self, path: &RepoPath) -> ChangeResult<PathBuf>
    where
        Sys: FsOpen + FsRemoveFile + FsRename,
    {
        let absolute = self.absolute(path);
        let directory = absolute.parent().unwrap_or(&self.root);
        set_aside::<Sys>(&absolute, directory).map_err(ChangeError::file(&absolute))
    }

    /// Take a file away as [`Self::remove`] does, but keep it under a new name in the
    /// root, and return the new path. Its own directory may have to make way.
    pub(crate) fn take_out<Sys>(&self, path: &RepoPath) -> ChangeResult<Option<PathBuf>>
    where
        Sys: FsOpen + FsRemoveDir + FsRemoveFile + FsRename,
    {
        let Occupant::Entry(_) = self.occupant(path)? else {
            self.remove::<Sys>(path)?;
            return Ok(None);
        };
        let absolute = self.absolute(path);
        let aside =
            set_aside::<Sys>(&absolute, &self.root).map_err(ChangeError::file(&absolute))?;
        self.prune_parents::<Sys>(path);
        Ok(Some(aside))
    }

    /// Give a file that was set aside or taken out its old path.
    pub(crate) fn put_back<Sys>(&self, path: &RepoPath, aside: &Path) -> ChangeResult<()>
    where
        Sys: FsCreateDir + FsRename,
    {
        self.create_parents::<Sys>(path)?;
        let absolute = self.absolute(path);
        Sys::rename(aside, &absolute).map_err(ChangeError::file(&absolute))
    }

    pub(crate) fn prune_parents<Sys: FsRemoveDir>(&self, path: &RepoPath) {
        if let Some(parent) = parents(path).last() {
            self.prune::<Sys>(&parent);
        }
    }

    /// Delete a directory if it is empty, and then its parents if they are.
    pub(crate) fn prune<Sys: FsRemoveDir>(&self, directory: &RepoPath) {
        let directories: Vec<RepoPath> = parents(directory).collect();
        for directory in iter::once(directory).chain(directories.iter().rev()) {
            match Sys::remove_dir(&self.absolute(directory)) {
                Ok(()) => {}
                Err(error) if is_absent(&error) => {}
                // One that still holds something refuses.
                Err(_) => return,
            }
        }
    }

    /// Delete the directory of a submodule that is not checked out.
    pub(crate) fn remove_submodule<Sys>(&self, path: &RepoPath) -> ChangeResult<()>
    where
        Sys: FsRemoveDir + FsRemoveFile,
    {
        if matches!(self.occupant(path)?, Occupant::Directory) {
            // One that is checked out keeps its files, as with git.
            let _ = Sys::remove_dir(&self.absolute(path));
        }
        // The path is absent now, or it is a directory, which this leaves alone.
        self.remove::<Sys>(path)
    }

    /// Delete a directory that holds nothing but directories.
    pub(crate) fn remove_hollow_directory<Sys>(&self, path: &RepoPath) -> ChangeResult<()>
    where
        Sys: FsRemoveDir,
    {
        for child in self.children(path)? {
            self.remove_hollow_directory::<Sys>(&child)?;
        }
        let absolute = self.absolute(path);
        Sys::remove_dir(&absolute).map_err(ChangeError::file(&absolute))
    }

    /// Create a directory unless there is one, and its parents.
    pub(crate) fn create_directory<Sys>(&self, path: &RepoPath) -> ChangeResult<()>
    where
        Sys: FsCreateDir + FsRemoveDir,
    {
        self.create_parents::<Sys>(path)
            .and_then(|()| self.create_child_directory::<Sys>(path))
            .inspect_err(|_| self.prune_parents::<Sys>(path))
    }

    fn create_parents<Sys: FsCreateDir>(&self, path: &RepoPath) -> ChangeResult<()> {
        parents(path).try_for_each(|parent| self.create_child_directory::<Sys>(&parent))
    }

    fn create_child_directory<Sys: FsCreateDir>(&self, path: &RepoPath) -> ChangeResult<()> {
        match self.metadata(path)? {
            None => {
                let absolute = self.absolute(path);
                Sys::create_dir(&absolute).map_err(ChangeError::file(&absolute))
            }
            Some(metadata) if metadata.is_dir() => Ok(()),
            Some(_) => Err(ChangeError::ContentMoved(path.clone())),
        }
    }

    /// Put a regular file or a symbolic link at a path, whose parents are created
    /// and whose previous entry is replaced in one step. Return what the system
    /// says about the new one.
    pub(crate) fn write<Sys: FsEdit>(
        &self,
        path: &RepoPath,
        mode: Mode,
        content: &mut dyn io::Read,
    ) -> ChangeResult<Metadata> {
        self.create_parents::<Sys>(path)
            .and_then(|()| self.replace::<Sys>(path, mode, content))
            .inspect_err(|_| self.prune_parents::<Sys>(path))
    }

    fn replace<Sys>(
        &self,
        path: &RepoPath,
        mode: Mode,
        content: &mut dyn io::Read,
    ) -> ChangeResult<Metadata>
    where
        Sys: FsOpen + FsRemoveFile + FsRename + FsSymlink + IoCopy,
    {
        let target = self.absolute(path);
        let directory = target.parent().unwrap_or(&self.root);
        let draft = if mode == Mode::SYMLINK && self.capabilities.symlink {
            draft_link::<Sys>(directory, content)
        } else {
            draft_file::<Sys>(directory, mode == Mode::FILE_EXECUTABLE, content)
        }
        .map_err(ChangeError::file(&target))?;
        draft
            .replace(&target)
            .and_then(|()| Metadata::from_path_no_follow(&target))
            .map_err(ChangeError::file(&target))
    }
}

/// A finished file under a temporary name, deleted unless it replaces another.
struct Draft<Sys: FsRemoveFile> {
    path: PathBuf,
    is_kept: bool,
    system: PhantomData<Sys>,
}

impl<Sys: FsRemoveFile> Draft<Sys> {
    fn replace(mut self, target: &Path) -> io::Result<()>
    where
        Sys: FsRename,
    {
        Sys::rename(&self.path, target)?;
        self.is_kept = true;
        Ok(())
    }
}

impl<Sys: FsRemoveFile> Drop for Draft<Sys> {
    fn drop(&mut self) {
        if !self.is_kept {
            let _ = Sys::remove_file(&self.path);
        }
    }
}

/// Create something under a name that nothing in the directory has.
fn draft<Sys: FsRemoveFile, Created>(
    directory: &Path,
    create: impl Fn(&Path) -> io::Result<Created>,
) -> io::Result<(Draft<Sys>, Created)> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    loop {
        let number = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = directory.join(format!(".gitgrs-{}-{number}", process::id()));
        match create(&path) {
            Ok(created) => {
                let draft = Draft {
                    path,
                    is_kept: false,
                    system: PhantomData,
                };
                return Ok((draft, created));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

/// Move a file into `directory`, under a name that is free there.
fn set_aside<Sys>(file: &Path, directory: &Path) -> io::Result<PathBuf>
where
    Sys: FsOpen + FsRemoveFile + FsRename,
{
    let (mut name, _) = draft_empty::<Sys>(directory, false)?;
    Sys::rename(file, &name.path)?;
    name.is_kept = true;
    Ok(name.path.clone())
}

fn draft_empty<Sys>(directory: &Path, is_executable: bool) -> io::Result<(Draft<Sys>, File)>
where
    Sys: FsOpen + FsRemoveFile,
{
    // The umask of the user takes its bits away from these.
    let permissions = if is_executable { 0o777 } else { 0o666 };
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(permissions);
    draft(directory, |path| Sys::open(&options, path))
}

fn draft_link<Sys>(directory: &Path, content: &mut dyn io::Read) -> io::Result<Draft<Sys>>
where
    Sys: FsRemoveFile + FsSymlink,
{
    let mut destination = Vec::new();
    content.read_to_end(&mut destination)?;
    let destination = destination.to_path().map_err(io::Error::other)?;
    let (draft, ()) = draft(directory, |path| Sys::symlink(destination, path))?;
    Ok(draft)
}

fn draft_file<Sys>(
    directory: &Path,
    is_executable: bool,
    content: &mut dyn io::Read,
) -> io::Result<Draft<Sys>>
where
    Sys: FsOpen + FsRemoveFile + IoCopy,
{
    let (draft, mut file) = draft_empty(directory, is_executable)?;
    Sys::copy(content, &mut file)?;
    Ok(draft)
}

#[cfg(test)]
mod tests;
