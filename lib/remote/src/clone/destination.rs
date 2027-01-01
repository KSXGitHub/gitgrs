use super::file_error;
use crate::{RemoteError, RemoteResult};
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
        let path = path::absolute(path).map_err(file_error(path))?;
        let mut destination = Self {
            path,
            created: Vec::new(),
            is_kept: false,
        };
        destination.create_directories()?;
        let path = &destination.path;
        let mut entries = fs::read_dir(path).map_err(file_error(path))?;
        if entries.next().is_some() {
            let path = path.clone();
            destination.keep();
            return Err(RemoteError::DestinationNotEmpty { path });
        }
        Ok(destination)
    }

    fn create_directories(&mut self) -> RemoteResult<()> {
        let missing = self
            .path
            .ancestors()
            .take_while(|ancestor| fs::symlink_metadata(ancestor).is_err())
            .map(Path::to_owned)
            .collect::<Vec<_>>();
        for directory in missing.into_iter().rev() {
            match fs::create_dir(&directory) {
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

    fn remove(&self) -> io::Result<()> {
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            } else {
                fs::remove_file(entry.path())?;
            }
        }
        for directory in self.created.iter().rev() {
            // This fails if anything else was put there.
            fs::remove_dir(directory)?;
        }
        Ok(())
    }
}

impl Drop for Destination {
    fn drop(&mut self) {
        if !self.is_kept {
            // The operation has failed for a reason that is worth more.
            let _ = self.remove();
        }
    }
}

#[cfg(test)]
mod tests;
