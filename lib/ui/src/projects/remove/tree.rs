//! Deleting the directory of a repository.
//!
//! Whatever stops it in the middle, what is left still looks like a repository, so that the
//! user can delete the rest. Moving the directory aside first would hide the rest instead.

use rustix::{
    fs::{AtFlags, CWD, Dir, Mode, OFlags, openat, unlinkat},
    io::Errno,
};
use std::{
    ffi::{CStr, CString},
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::Path,
};

const GIT_DIRECTORY: &CStr = c".git";
/// What tells a bare repository from another directory. All of it has to be there.
const SIGNS: [&CStr; 3] = [c"objects", c"refs", c"HEAD"];

/// Delete a directory, unless `goes_on` says at some point that it should stop. No link is
/// followed, not even one that somebody puts there meanwhile.
pub(super) fn delete_repository(path: &Path, goes_on: &dyn Fn() -> bool) -> io::Result<()> {
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let directory = openat(CWD, path, flags, Mode::empty())?;
    let directory = directory.as_fd();
    let names = names_in(directory)?;
    let is_last = |name: &&CString| {
        let name = name.as_c_str();
        name == GIT_DIRECTORY || SIGNS.contains(&name)
    };
    for name in names.iter().filter(|name| !is_last(name)) {
        delete(directory, name, goes_on)?;
    }
    // Empty directories are as good a sign as full ones.
    for name in SIGNS {
        if let Some(inner) = open_directory(directory, name)? {
            empty(inner.as_fd(), goes_on)?;
        }
    }
    if names.iter().any(|name| name.as_c_str() == GIT_DIRECTORY) {
        delete(directory, GIT_DIRECTORY, goes_on)?;
    }
    // From here on there is nothing left that takes time.
    for name in SIGNS {
        delete(directory, name, &|| true)?;
    }
    Ok(unlinkat(CWD, path, AtFlags::REMOVEDIR)?)
}

fn names_in(directory: BorrowedFd<'_>) -> io::Result<Vec<CString>> {
    let mut names = Vec::new();
    for entry in Dir::read_from(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        if name != c"." && name != c".." {
            names.push(name.to_owned());
        }
    }
    Ok(names)
}

/// Open a directory. Anything else is none, and so is a link to one.
fn open_directory(parent: BorrowedFd<'_>, name: &CStr) -> io::Result<Option<OwnedFd>> {
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    match openat(parent, name, flags, Mode::empty()) {
        Ok(directory) => Ok(Some(directory)),
        Err(Errno::NOTDIR | Errno::LOOP | Errno::NOENT) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn empty(directory: BorrowedFd<'_>, goes_on: &dyn Fn() -> bool) -> io::Result<()> {
    for name in names_in(directory)? {
        delete(directory, &name, goes_on)?;
    }
    Ok(())
}

/// Delete something with everything in it. It is no failure if it is not there.
fn delete(parent: BorrowedFd<'_>, name: &CStr, goes_on: &dyn Fn() -> bool) -> io::Result<()> {
    if !goes_on() {
        return Err(io::Error::other("cancelled with a part of it deleted"));
    }
    if let Some(directory) = open_directory(parent, name)? {
        empty(directory.as_fd(), goes_on)?;
        return Ok(unlinkat(parent, name, AtFlags::REMOVEDIR)?);
    }
    match unlinkat(parent, name, AtFlags::empty()) {
        Ok(()) | Err(Errno::NOENT) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests;
