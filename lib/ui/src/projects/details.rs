use crate::env::Env;
use gitgrs_git::{GitError, Head, Repository};
use gitgrs_worker::Task;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// How many repositories are looked at at once. Each has a thread of its own, because one on
/// a server that is gone can take minutes to fail.
const MOST_READERS: usize = 8;

/// What the list says about the repositories in it beyond their paths.
#[derive(Default)]
pub(super) struct AllDetails(HashMap<PathBuf, Details>);

#[derive(Default)]
struct Details {
    state: State,
    job: Option<Task<Option<String>, GitError>>,
    /// Whether to read the repository again, and show what is known until then.
    is_outdated: bool,
}

#[derive(Default)]
enum State {
    #[default]
    Unknown,
    /// The branch that is checked out, unless there is none.
    Read(Option<String>),
    Missing(String),
}

/// What is known about one repository so far.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Known<'details> {
    Nothing,
    Branch(&'details str),
    /// Why the repository cannot be opened.
    Missing(&'details str),
}

fn read(path: &Path) -> Result<Option<String>, GitError> {
    Ok(match Repository::open(path)?.head() {
        Head::Branch { name, .. } | Head::Unborn(Some(name)) => Some(name.to_string()),
        Head::Detached(_) => Some("HEAD".to_owned()),
        Head::Unborn(None) | Head::Unreadable => None,
    })
}

impl AllDetails {
    /// Look at every repository again.
    pub(super) fn outdate(&mut self) {
        for details in self.0.values_mut() {
            details.is_outdated = true;
        }
    }

    /// What is known about a repository that is on screen. It is read if that is nothing.
    pub(super) fn of(&mut self, path: &Path, env: &Env<'_>) -> Known<'_> {
        let details = self.0.get(path);
        let is_wanted = details.is_none_or(|details| details.is_outdated && details.job.is_none());
        if is_wanted && self.readers() < MOST_READERS {
            let details = self.0.entry(path.to_owned()).or_default();
            let path = path.to_owned();
            details.job = Some(env.spawner.spawn_waiting(move |_, _| read(&path)));
            details.is_outdated = false;
        }
        match self.0.get(path).map(|details| &details.state) {
            None | Some(State::Unknown | State::Read(None)) => Known::Nothing,
            Some(State::Read(Some(branch))) => Known::Branch(branch),
            Some(State::Missing(reason)) => Known::Missing(reason),
        }
    }

    /// Take over what has been read.
    pub(super) fn poll(&mut self) {
        for details in self.0.values_mut() {
            if let Some(result) = details.job.as_mut().and_then(Task::poll) {
                details.job = None;
                details.state = match result {
                    Ok(branch) => State::Read(branch),
                    Err(error) => State::Missing(error.to_string()),
                };
            }
        }
    }

    fn readers(&self) -> usize {
        let details = self.0.values();
        details.filter(|details| details.job.is_some()).count()
    }
}
