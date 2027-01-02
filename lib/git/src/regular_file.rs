use crate::{GitError, GitResult};
use rustix::{
    fs::{Mode, OFlags, open},
    io::Errno,
};
use std::{fs::File, io, path::Path};

/// Open a regular file to read it.
///
/// Anything else at the path is the error [`GitError::Irregular`], be it a symbolic link, and
/// even if it gets there at the last moment. A program that opens a named pipe would wait until
/// another one writes to it.
///
/// # Errors
///
/// If there is no such file or it may not be read.
pub fn open_regular_file(path: &Path) -> GitResult<File> {
    let fail = |source| GitError::File {
        path: path.to_owned(),
        source,
    };
    let irregular = || GitError::Irregular(path.to_owned());
    // To open some devices is to change them, so a look at the open file would be too late.
    if !path.symlink_metadata().map_err(fail)?.is_file() {
        return Err(irregular());
    }
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = match open(path, flags, Mode::empty()) {
        Ok(file) => File::from(file),
        // A symbolic link, or a socket.
        Err(Errno::LOOP | Errno::NXIO) => return Err(irregular()),
        Err(error) => return Err(fail(io::Error::from(error))),
    };
    if file.metadata().map_err(fail)?.is_file() {
        Ok(file)
    } else {
        Err(irregular())
    }
}

/// Refuse a pipe at the root of the working directory if it has a name that means something to
/// git, because the library would wait for it. Nobody looks at the directories below, where git
/// itself waits for such a pipe.
pub(crate) fn check_git_files(repository: &gix::Repository) -> GitResult<()> {
    let Some(root) = repository.workdir() else {
        return Ok(());
    };
    for name in [".gitattributes", ".gitignore", ".gitmodules"] {
        let path = root.join(name);
        let kind = path.symlink_metadata().map(|metadata| metadata.file_type());
        if kind.is_ok_and(|kind| !kind.is_file() && !kind.is_dir() && !kind.is_symlink()) {
            return Err(GitError::Irregular(path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
