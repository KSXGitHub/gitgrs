use crate::{GitError, GitResult};
use rustix::{
    fs::{Mode, OFlags, open},
    io::Errno,
};
use std::{fs::File, io, path::Path};

/// Open a regular file to read it.
///
/// A program that opens a named pipe waits until another one writes to it, and a device can do
/// anything. So whatever else stands at the path is the error [`GitError::Irregular`], be it a
/// symbolic link, and even if it gets there at the last moment.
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
    // Opening some devices changes them, which the look at the open file is too late for.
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

#[cfg(test)]
mod tests;
