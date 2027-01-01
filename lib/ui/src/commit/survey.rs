use super::files::Files;
use gitgrs_change::{Unfinished, unfinished};
use gitgrs_git::{GitResult, RepoPath, Repository};
use gitgrs_worker::Cancel;

/// What there is to commit.
pub(super) struct Survey {
    pub(super) files: Files,
    /// What waits to be finished by a commit.
    pub(super) unfinished: Option<Unfinished>,
}

impl Survey {
    pub(super) fn read(repository: &Repository, cancel: &Cancel) -> GitResult<Self> {
        let work_dir = repository.work_dir()?;
        let is_present = |path: &RepoPath| {
            let path = work_dir.join(path.as_path());
            path.symlink_metadata().is_ok()
        };
        // Without a list of them, the status still names those that have changed.
        let submodules = repository.submodules().unwrap_or_default();
        let status = repository.status(cancel)?;
        let has_submodules = !(submodules.is_empty() && status.dirty_submodules.is_empty());
        Ok(Self {
            files: Files::new(status, has_submodules, is_present),
            unfinished: unfinished(repository),
        })
    }
}
