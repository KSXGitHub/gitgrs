use crate::{
    env::{Env, WindowCommand},
    notice::Notice,
};
use gitgrs_git::{FileVersion, GitError, Repository};
use gitgrs_worker::{JobFailure, Task};
use std::{fs, io, path::PathBuf, sync::Arc};
use tempfile::TempDir;

/// Files that were written for other programs to open. They go away with the window.
#[derive(Default)]
pub(crate) struct External {
    directory: Option<Arc<TempDir>>,
    jobs: Vec<Task<PathBuf, GitError>>,
}

impl External {
    /// Write a file of a commit to where another program can read it.
    pub(crate) fn open(&mut self, repository: Repository, version: FileVersion, env: &mut Env<'_>) {
        let directory = match self.directory() {
            Ok(directory) => directory,
            Err(error) => {
                let title = "There is no place for temporary files";
                return env.report(Notice::error(title, &error));
            }
        };
        self.jobs.push(env.spawner.spawn(move |_, _| {
            let bytes = repository.raw_content(&version)?;
            let write = || {
                // A directory of its own, so that the file can keep its name.
                let directory = tempfile::Builder::new()
                    .tempdir_in(directory.path())?
                    .keep();
                let name = version.path.as_path().file_name().unwrap_or_default();
                let path = directory.join(name);
                fs::write(&path, bytes)?;
                Ok(path)
            };
            write().map_err(|source| GitError::File {
                path: directory.path().to_owned(),
                source,
            })
        }));
    }

    fn directory(&mut self) -> io::Result<Arc<TempDir>> {
        if let Some(directory) = &self.directory {
            return Ok(Arc::clone(directory));
        }
        let directory = Arc::new(tempfile::Builder::new().prefix("gitgrs-").tempdir()?);
        self.directory = Some(Arc::clone(&directory));
        Ok(directory)
    }

    /// Open what has been written.
    pub(crate) fn poll(&mut self, env: &mut Env<'_>) {
        self.jobs.retain_mut(|job| {
            match job.poll() {
                None => return true,
                Some(Ok(path)) => env.command(WindowCommand::OpenFile(path)),
                Some(Err(JobFailure::Failed(error))) => {
                    env.report(Notice::error("The file could not be opened", &error));
                }
                Some(Err(_)) => {}
            }
            false
        });
    }
}
