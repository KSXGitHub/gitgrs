//! Which windows the command line asks for.

use crate::{arguments::Arguments, file_uri::path_of, windows::Problem};
use derive_more::{Display, Error};
use gitgrs_git::{GitError, GitResult, Repository};
use gitgrs_ui::Start;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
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

/// Find the repositories to open, and create the missing ones if that is asked for.
pub(crate) fn prepare(arguments: &Arguments, place: &Place<'_>) -> Startup {
    let named = if arguments.repositories.is_empty() {
        place.git_dir.as_slice()
    } else {
        &arguments.repositories
    };
    let mut startup = Startup::default();
    for argument in named {
        startup.add(path_of(argument), arguments);
    }
    if named.is_empty() && arguments.creates {
        startup.add(place.directory.to_owned(), arguments);
    }
    if !named.is_empty() || arguments.creates {
        if startup.windows.is_empty() && !place.has_terminal {
            // Nobody would learn of the failure without a window.
            startup.windows.push(arguments.start_on(None));
        }
        return startup;
    }
    // A directory without a repository is where the list of projects is wanted.
    let here = Repository::discover(place.directory)
        .ok()
        .filter(|_| !arguments.ignores_directory);
    let here = here.map(|repository| repository.location().root().to_owned());
    startup.windows.push(arguments.start_on(here));
    startup
}

impl Startup {
    fn add(&mut self, path: PathBuf, arguments: &Arguments) {
        let root = match self.find(&path, arguments.creates) {
            Ok(repository) => repository.location().root().to_owned(),
            Err(source) => return self.failures.push(StartupError { path, source }),
        };
        let mut windows = self.windows.iter();
        if windows.any(|window| window.repository.as_ref() == Some(&root)) {
            return;
        }
        self.windows.push(arguments.start_on(Some(root)));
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
        if found.is_ok() || !creates {
            return found;
        }
        let repository = Repository::init(path)?;
        self.created.push(repository.location().root().to_owned());
        Ok(repository)
    }
}

#[cfg(test)]
mod tests;
