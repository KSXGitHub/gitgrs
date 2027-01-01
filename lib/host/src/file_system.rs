use crate::Host;
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::unix,
    path::{Path, PathBuf},
};

pub trait FsCanonicalize {
    fn canonicalize(path: &Path) -> io::Result<PathBuf>;
}

pub trait FsCopy {
    fn copy(from: &Path, to: &Path) -> io::Result<u64>;
}

pub trait FsCreate {
    /// A file that is open for writing.
    type File: io::Write;

    fn create(path: &Path) -> io::Result<Self::File>;
}

pub trait FsCreateDir {
    fn create_dir(path: &Path) -> io::Result<()>;
}

pub trait FsCreateDirAll {
    fn create_dir_all(path: &Path) -> io::Result<()>;
}

pub trait FsLock: FsCreate {
    fn lock(file: &Self::File) -> io::Result<()>;
}

pub trait FsOpen {
    fn open(options: &OpenOptions, path: &Path) -> io::Result<File>;
}

pub trait FsReadToString {
    fn read_to_string(path: &Path) -> io::Result<String>;
}

pub trait FsRemoveDir {
    fn remove_dir(path: &Path) -> io::Result<()>;
}

pub trait FsRemoveFile {
    fn remove_file(path: &Path) -> io::Result<()>;
}

pub trait FsRename {
    fn rename(from: &Path, to: &Path) -> io::Result<()>;
}

pub trait FsSymlink {
    fn symlink(original: &Path, link: &Path) -> io::Result<()>;
}

pub trait FsSyncAll: FsCreate {
    fn sync_all(file: &Self::File) -> io::Result<()>;
}

impl FsCanonicalize for Host {
    fn canonicalize(path: &Path) -> io::Result<PathBuf> {
        fs::canonicalize(path)
    }
}

impl FsCopy for Host {
    fn copy(from: &Path, to: &Path) -> io::Result<u64> {
        fs::copy(from, to)
    }
}

impl FsCreate for Host {
    type File = File;

    fn create(path: &Path) -> io::Result<File> {
        File::create(path)
    }
}

impl FsCreateDir for Host {
    fn create_dir(path: &Path) -> io::Result<()> {
        fs::create_dir(path)
    }
}

impl FsCreateDirAll for Host {
    fn create_dir_all(path: &Path) -> io::Result<()> {
        fs::create_dir_all(path)
    }
}

impl FsLock for Host {
    fn lock(file: &File) -> io::Result<()> {
        file.lock()
    }
}

impl FsOpen for Host {
    fn open(options: &OpenOptions, path: &Path) -> io::Result<File> {
        options.open(path)
    }
}

impl FsReadToString for Host {
    fn read_to_string(path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }
}

impl FsRemoveDir for Host {
    fn remove_dir(path: &Path) -> io::Result<()> {
        fs::remove_dir(path)
    }
}

impl FsRemoveFile for Host {
    fn remove_file(path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }
}

impl FsRename for Host {
    fn rename(from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }
}

impl FsSymlink for Host {
    fn symlink(original: &Path, link: &Path) -> io::Result<()> {
        unix::fs::symlink(original, link)
    }
}

impl FsSyncAll for Host {
    fn sync_all(file: &File) -> io::Result<()> {
        file.sync_all()
    }
}
