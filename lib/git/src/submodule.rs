use crate::{GitResult, RepoPath, Repository, regular_file::check_git_files};
use bstr::BString;
use std::collections::HashSet;

/// A repository that another one records a commit of.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Submodule {
    pub path: RepoPath,
    /// Where it was cloned from, as the configuration writes it.
    pub url: BString,
}

impl Repository {
    /// The submodules, apart from those that the configuration keeps out of sight.
    ///
    /// # Errors
    ///
    /// If `.gitmodules` cannot be read.
    pub fn submodules(&self) -> GitResult<Vec<Submodule>> {
        let local = self.local();
        check_git_files(&local)?;
        let Some(submodules) = local.submodules()? else {
            return Ok(Vec::new());
        };
        let shown = submodules.filter(|submodule| !is_hidden(&local, submodule));
        let read = |submodule: gix::Submodule<'_>| {
            let url = submodule.url().map(|url| url.to_bstring());
            Some(Submodule {
                path: submodule.path().ok()?.into(),
                url: url.unwrap_or_default(),
            })
        };
        Ok(shown.filter_map(read).collect())
    }

    /// Open the repository of a submodule, or nothing if it has not been cloned or
    /// there is no submodule at `path`.
    ///
    /// # Errors
    ///
    /// If `.gitmodules` or the repository of the submodule cannot be read.
    pub fn open_submodule(&self, path: &RepoPath) -> GitResult<Option<Self>> {
        let local = self.local();
        check_git_files(&local)?;
        let Some(mut submodules) = local.submodules()? else {
            return Ok(None);
        };
        let is_wanted = |submodule: &gix::Submodule<'_>| {
            let found = submodule.path().ok().map(RepoPath::from);
            found.as_ref() == Some(path)
        };
        let Some(submodule) = submodules.find(is_wanted) else {
            return Ok(None);
        };
        let Some(opened) = submodule.open()? else {
            return Ok(None);
        };
        // A submodule without files knows only where its objects are.
        let directory = opened.workdir().unwrap_or(opened.git_dir());
        Self::open(directory).map(Some)
    }
}

/// Submodules that the configuration keeps out of sight.
pub(crate) fn hidden_submodules(local: &gix::Repository) -> GitResult<HashSet<RepoPath>> {
    let Some(submodules) = local.submodules()? else {
        return Ok(HashSet::new());
    };
    let paths = submodules
        .filter(|submodule| is_hidden(local, submodule))
        .map(|hidden| hidden.path())
        .filter_map(Result::ok);
    Ok(paths.map(Into::into).collect())
}

fn is_hidden(local: &gix::Repository, submodule: &gix::Submodule<'_>) -> bool {
    let key = format!("submodule.{}.gitgignore", submodule.name());
    let config = local.config_snapshot();
    config.boolean(key.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests;
