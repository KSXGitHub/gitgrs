//! Which windows the command line asks for.

use crate::{arguments::Arguments, file_uri::path_of, windows::Problem};
use derive_more::{Display, Error};
use gitgrs_git::{GitError, GitResult, Repository};
use gitgrs_ui::Start;
use std::{
    ffi::OsString,
    fs,
    path::{self, Component, Path, PathBuf},
};

/// Where the program was started.
pub(crate) struct Place<'place> {
    pub(crate) directory: &'place Path,
    /// `GIT_DIR`, which stands for the repository if the command line names none.
    pub(crate) git_dir: Option<OsString>,
    /// Whether the user can read there what goes wrong.
    pub(crate) has_terminal: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Startup {
    pub(crate) windows: Vec<Start>,
    /// The repositories that are new.
    pub(crate) created: Vec<PathBuf>,
    pub(crate) failures: Vec<StartupError>,
}

/// A repository that cannot be shown.
#[derive(Debug, Display, Error)]
#[display("{}: {source}", path.display())]
pub(crate) struct StartupError {
    path: PathBuf,
    source: GitError,
}

/// The path from the root, which a message can name. “.” would not say where that is.
fn whole(path: &Path) -> PathBuf {
    let Ok(absolute) = path::absolute(path) else {
        return path.to_owned();
    };
    let leads_upwards = |part| part == Component::ParentDir;
    if absolute.components().any(leads_upwards) {
        return fs::canonicalize(path).unwrap_or(absolute);
    }
    absolute
}

/// Find the repositories to open, and create the missing ones if that is asked for.
pub(crate) fn prepare(arguments: &Arguments, place: &Place<'_>) -> Startup {
    let named = if arguments.repositories.is_empty() {
        place.git_dir.as_slice()
    } else {
        &arguments.repositories
    };
    let work_tree = arguments.work_tree.as_deref().map(Path::new);
    // It belongs to the repository that is not named, as with git.
    let work_tree = work_tree.filter(|_| arguments.repositories.is_empty());
    let work_tree = work_tree.map(whole);
    let work_tree = work_tree.as_deref();
    let mut startup = Startup::default();
    for argument in named {
        startup.add(whole(&path_of(argument)), work_tree, arguments);
    }
    if named.is_empty() && arguments.creates {
        startup.add(whole(place.directory), None, arguments);
    }
    if !named.is_empty() || arguments.creates {
        if startup.windows.is_empty() && !place.has_terminal {
            // Nobody would learn of the failure without a window.
            startup.windows.push(arguments.start_on(None));
        }
        return startup;
    }
    // A directory without a repository is where the list of projects is wanted.
    let here = (!arguments.ignores_directory).then(|| Repository::discover(place.directory));
    match here {
        Some(Ok(here)) => startup.add(here.address().to_owned(), work_tree, arguments),
        here => {
            startup.windows.push(arguments.start_on(None));
            if let Some(Err(source @ GitError::Format(_))) = here {
                let path = whole(place.directory);
                startup.failures.push(StartupError { path, source });
            }
        }
    }
    startup
}

impl Startup {
    /// Without a `work_tree`, the repository says where its working directory is.
    fn add(&mut self, path: PathBuf, work_tree: Option<&Path>, arguments: &Arguments) {
        let found = self.find(&path, arguments.creates);
        let found = found.and_then(|repository| match work_tree {
            Some(work_tree) => repository.with_work_dir(work_tree),
            None => Ok(repository),
        });
        let (address, work_tree) = match found {
            Ok(repository) => (
                repository.address().to_owned(),
                repository.chosen_work_dir().map(Path::to_owned),
            ),
            Err(source) => return self.failures.push(StartupError { path, source }),
        };
        let mut windows = self.windows.iter();
        if windows.any(|window| window.repository.as_ref() == Some(&address)) {
            return;
        }
        self.windows.push(Start {
            work_tree,
            ..arguments.start_on(Some(address))
        });
    }

    /// What the first window says about the failures, if there are any.
    pub(crate) fn problem(&self) -> Option<Problem> {
        let title = match self.failures.len() {
            0 => return None,
            1 => "A repository could not be opened",
            _ => "Some repositories could not be opened",
        };
        let reasons: Vec<_> = self.failures.iter().map(ToString::to_string).collect();
        Some(Problem {
            title: title.to_owned(),
            text: reasons.join("\n"),
        })
    }

    fn find(&mut self, path: &Path, creates: bool) -> GitResult<Repository> {
        let found = Repository::discover(path);
        // There is a repository, even if it is not supported.
        let is_there = matches!(found, Ok(_) | Err(GitError::Format(_)));
        if is_there || !creates {
            return found;
        }
        let repository = Repository::init(path)?;
        self.created.push(repository.location().root().to_owned());
        Ok(repository)
    }
}

#[cfg(test)]
mod tests;
