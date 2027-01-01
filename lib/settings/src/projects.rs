use crate::StoredPath;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The repositories in the list of projects.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Projects {
    #[serde(default, rename = "project")]
    list: Vec<Project>,
}

/// A repository that was opened or added.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Project {
    /// The work tree, or the git directory of a bare repository.
    pub path: StoredPath,
    /// When it was last opened, in seconds since 1970.
    pub opened: i64,
}

impl Projects {
    #[must_use]
    pub fn count(&self) -> usize {
        self.list.len()
    }

    /// The most recently opened first.
    #[must_use]
    pub fn by_recency(&self) -> Vec<Project> {
        let mut projects = self.list.clone();
        projects.sort_by_key(|project| std::cmp::Reverse(project.opened));
        projects
    }

    /// Note that a repository was opened or added. An earlier time than the known one counts
    /// for nothing.
    pub fn touch(&mut self, path: &Path, opened: i64) {
        let mut projects = self.list.iter_mut();
        match projects.find(|project| project.path.as_ref() == path) {
            Some(project) => project.opened = project.opened.max(opened),
            None => self.list.push(Project {
                path: path.to_owned().into(),
                opened,
            }),
        }
    }

    pub fn remove(&mut self, path: &Path) {
        self.list.retain(|project| project.path.as_ref() != path);
    }
}

#[cfg(test)]
mod tests;
