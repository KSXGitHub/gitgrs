use super::file_error;
use crate::{RemoteError, RemoteResult};
use gitgrs_host::{FsCreateDir, FsRemoveFile, Host};
use std::{
    fs, io,
    path::{self, Path, PathBuf},
};

/// A directory that is filled, and emptied again unless [`Self::keep`] is called.
pub(super) struct Destination {
    path: PathBuf,
    /// The directories that were made for it, from the outermost to itself.
    created: Vec<PathBuf>,
    is_kept: bool,
}

impl Destination {
    /// Make the directory along with those above it, or take one that is empty.
    pub(super) fn claim(path: &Path) -> RemoteResult<Self> {
        Self::claim_on::<Host>(path)
    }

    fn claim_on<Sys: FsCreateDir>(path: &Path) -> RemoteResult<Self> {
        let path = path::absolute(path).map_err(file_error(path))?;
        let mut destination = Self {
            path,
            created: Vec::new(),
            is_kept: false,
        };
        destination.create_directories::<Sys>()?;
        let path = &destination.path;
        let mut entries = fs::read_dir(path).map_err(file_error(path))?;
        if entries.next().is_some() {
            let path = path.clone();
            destination.keep();
            return Err(RemoteError::DestinationNotEmpty { path });
        }
        Ok(destination)
    }

    fn create_directories<Sys: FsCreateDir>(&mut self) -> RemoteResult<()> {
        let missing = self
            .path
            .ancestors()
            .take_while(|ancestor| fs::symlink_metadata(ancestor).is_err())
            .map(Path::to_owned)
            .collect::<Vec<_>>();
        for directory in missing.into_iter().rev() {
            match Sys::create_dir(&directory) {
                Ok(()) => self.created.push(directory),
                // Somebody else made it in the meantime.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(file_error(&directory)(error)),
            }
        }
        Ok(())
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn keep(mut self) {
        self.is_kept = true;
    }

    /// Remove as much as possible. The caller reports why the operation failed, and
    /// not why something stays.
    fn remove_on<Sys: FsRemoveFile>(&self) {
        let entries = fs::read_dir(&self.path).into_iter().flatten().flatten();
        for entry in entries {
            let path = entry.path();
            let is_directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
            let _ = if is_directory {
                fs::remove_dir_all(path)
            } else {
                Sys::remove_file(&path)
            };
        }
        for directory in self.created.iter().rev() {
            // This fails if anything else was put there.
            let _ = fs::remove_dir(directory);
        }
    }
}

impl Drop for Destination {
    fn drop(&mut self) {
        if !self.is_kept {
            self.remove_on::<Host>();
        }
    }
}

#[cfg(test)]
mod tests;
