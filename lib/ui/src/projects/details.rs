use crate::env::Env;
use gitgrs_doap::{Project, parse};
use gitgrs_git::{BranchName, CommitId, GitError, Head, RepoPath, Repository, TreeEntry};
use gitgrs_text::spell_controls;
use gitgrs_worker::Task;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// How many repositories are looked at at once. Each has a thread of its own, because one on
/// a server that is gone can take minutes to fail.
const MOST_READERS: usize = 8;
/// More than this is not read for the sake of a name.
const MOST_DOAP_BYTES: u64 = 256 << 10;

/// What the list says about the repositories in it beyond their paths.
#[derive(Default)]
pub(super) struct AllDetails(HashMap<PathBuf, Details>);

#[derive(Default)]
struct Details {
    state: State,
    job: Option<Task<Read, GitError>>,
    /// Whether to read the repository again, and show what is known until then.
    is_outdated: bool,
}

#[derive(Default)]
enum State {
    #[default]
    Unknown,
    Read(Read),
    Missing(String),
}

/// What a repository says.
#[derive(Debug, Default)]
pub(super) struct Read {
    /// The branch that is checked out, unless there is none.
    pub(super) branch: Option<String>,
    /// What the project says about itself.
    pub(super) project: Project,
}

/// What is known about one repository so far.
#[derive(Clone, Copy, Debug)]
pub(super) enum Known<'details> {
    Nothing,
    Read(&'details Read),
    /// Why the repository cannot be opened.
    Missing(&'details str),
}

fn spelled(branch: &BranchName) -> String {
    spell_controls(&branch.to_string()).into_owned()
}

fn read(path: &Path) -> Result<Read, GitError> {
    let repository = Repository::open(path)?;
    let (branch, commit) = match repository.head() {
        Head::Branch { name, commit } => (Some(spelled(&name)), Some(commit)),
        Head::Detached(commit) => (Some("HEAD".to_owned()), Some(commit)),
        Head::Unborn(name) => (name.as_ref().map(spelled), None),
        Head::Unreadable => (None, None),
    };
    // A project says nothing about itself if what it says cannot be read.
    let project = commit.and_then(|commit| read_project(&repository, commit));
    Ok(Read {
        branch,
        project: project.unwrap_or_default(),
    })
}

/// What the first `*.doap` file of a commit says.
fn read_project(repository: &Repository, commit: CommitId) -> Option<Project> {
    let tree = repository.tree_of(commit).ok()?;
    let entries = repository.directory(tree, &RepoPath::default()).ok()?;
    let file = entries.into_iter().find_map(|entry| match entry {
        TreeEntry::File(file) if file.path.as_bstr().ends_with(b".doap") => Some(file),
        _ => None,
    })?;
    if repository.raw_size(&file).ok()? > MOST_DOAP_BYTES {
        return None;
    }
    let content = repository.raw_content(&file).ok()?;
    parse(str::from_utf8(&content).ok()?).ok()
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
            None | Some(State::Unknown) => Known::Nothing,
            Some(State::Read(read)) => Known::Read(read),
            Some(State::Missing(reason)) => Known::Missing(reason),
        }
    }

    /// Take over what has been read.
    pub(super) fn poll(&mut self) {
        for details in self.0.values_mut() {
            if let Some(result) = details.job.as_mut().and_then(Task::poll) {
                details.job = None;
                details.state = match result {
                    Ok(read) => State::Read(read),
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
