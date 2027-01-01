use gix_pack::bundle::write::Outcome;
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

/// The file that protects a new pack until a ref needs its objects.
pub(crate) struct KeepFile(PathBuf);

impl KeepFile {
    /// The file of the pack that was written, unless that pack was there before.
    pub(crate) fn of(written: Outcome) -> Option<Self> {
        written.keep_path.map(Self)
    }
}

impl Drop for KeepFile {
    fn drop(&mut self) {
        // If the file stays, no better pack replaces this one, and the objects can
        // still be read.
        let _ = fs::remove_file(&self.0);
    }
}

/// The keep files that a directory has. What is new among them after a failed fetch
/// is what the library has left behind without saying so.
pub(crate) struct KeepFiles {
    directory: PathBuf,
    known: HashSet<PathBuf>,
}

impl KeepFiles {
    pub(crate) fn of(directory: PathBuf) -> Self {
        let known = keep_files(&directory).collect();
        Self { directory, known }
    }

    /// Remove the files that are new, apart from those of git, which are not empty.
    pub(crate) fn remove_new(&self) {
        for path in keep_files(&self.directory) {
            let is_empty = fs::metadata(&path).is_ok_and(|file| file.len() == 0);
            if is_empty && !self.known.contains(&path) {
                drop(KeepFile(path));
            }
        }
    }
}

fn keep_files(directory: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension() == Some(OsStr::new("keep")))
}

#[cfg(test)]
mod tests;
