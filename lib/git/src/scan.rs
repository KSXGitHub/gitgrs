//! Looking for repositories in a directory.

use gitgrs_worker::Cancel;
use std::{
    fs::{self, DirEntry},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// What a bare repository has, as does the git directory of any other.
const GIT_DIR_ENTRIES: [&str; 3] = ["HEAD", "objects", "refs"];

/// Whether a directory is the root of a repository, going by the names of what it contains.
#[must_use]
pub fn looks_like_repository(directory: &Path) -> bool {
    directory.join(".git").exists()
        || GIT_DIR_ENTRIES
            .iter()
            .all(|entry| directory.join(entry).exists())
}

/// Find the repositories in a directory and in everything below it, until the job is
/// cancelled.
///
/// It passes over hidden directories, links, and directories that cannot be read. What a
/// repository contains is not searched.
pub fn scan_for_repositories(root: PathBuf, cancel: &Cancel, mut on_found: impl FnMut(PathBuf)) {
    let mut waiting = vec![root];
    while let Some(directory) = waiting.pop() {
        if cancel.is_cancelled() {
            return;
        }
        if looks_like_repository(&directory) {
            on_found(directory);
        } else {
            let mut inner = visible_directories(&directory);
            // The last one is the next to be searched.
            inner.sort_unstable_by(|left, right| right.cmp(left));
            waiting.append(&mut inner);
        }
    }
}

fn visible_directories(directory: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    let directories = entries.filter(is_visible_directory);
    directories.map(|entry| entry.path()).collect()
}

fn is_visible_directory(entry: &DirEntry) -> bool {
    let is_hidden = entry.file_name().as_bytes().starts_with(b".");
    !is_hidden && entry.file_type().is_ok_and(|kind| kind.is_dir())
}

#[cfg(test)]
mod tests;
