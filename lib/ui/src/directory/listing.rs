use crate::env::Env;
use gitgrs_git::looks_like_repository;
use gitgrs_worker::Task;
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

/// A directory in the one that is listed.
pub(super) struct Entry {
    pub(super) name: OsString,
    pub(super) is_repository: bool,
}

/// What is in a directory, as far as it is known.
#[derive(Default)]
pub(super) struct Listing {
    directory: Option<PathBuf>,
    job: Option<Task<Vec<Entry>, io::Error>>,
    pub(super) entries: Vec<Entry>,
    /// Why the directory cannot be read.
    pub(super) problem: Option<io::Error>,
}

/// The directories in `directory`, and the links to some, by name.
fn read(directory: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(directory)?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            entries.push(Entry {
                name: entry.file_name(),
                is_repository: looks_like_repository(&path),
            });
        }
    }
    entries.sort_by_cached_key(|entry| entry.name.to_string_lossy().to_lowercase());
    Ok(entries)
}

impl Listing {
    /// Read `directory` unless it is the one that was read last, and take over the result.
    pub(super) fn update(&mut self, directory: &Path, env: &Env<'_>) {
        if self.directory.as_deref() != Some(directory) {
            let path = directory.to_owned();
            *self = Self {
                directory: Some(path.clone()),
                // A directory on a server that is gone holds up no other job.
                job: Some(env.spawner.spawn_waiting(move |_, _| read(&path))),
                ..Self::default()
            };
        }
        match self.job.as_mut().and_then(Task::poll) {
            None => return,
            Some(Ok(entries)) => self.entries = entries,
            Some(Err(failure)) => {
                self.problem = Some(match failure {
                    gitgrs_worker::JobFailure::Failed(error) => error,
                    failure => io::Error::other(failure.to_string()),
                });
            }
        }
        self.job = None;
    }

    pub(super) fn is_reading(&self) -> bool {
        self.job.is_some()
    }
}
