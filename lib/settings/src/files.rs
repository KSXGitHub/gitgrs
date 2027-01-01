use crate::{
    CommitState, Inputs, Messages, PersonalWords, Preferences, Projects, StoreError, Stored,
    WindowState,
    bookmarks::read_bookmarks,
    directories::{Directories, UnknownHome},
};
use gitgrs_host::Host;
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

/// Everything that is kept in files.
pub struct Files {
    pub preferences: Stored<Preferences>,
    pub projects: Stored<Projects>,
    pub messages: Stored<Messages>,
    pub inputs: Stored<Inputs>,
    pub words: Stored<PersonalWords>,
    pub window: Stored<WindowState>,
    pub commit: Stored<CommitState>,
}

impl Files {
    /// Load the files of the user, along with an error for each that is broken.
    ///
    /// # Errors
    ///
    /// If the home directory of the user is not known.
    pub fn of_user() -> Result<(Self, Vec<StoreError>), UnknownHome> {
        Directories::of_user::<Host>().map(|directories| Self::load(&directories))
    }

    /// Keep every file in one directory.
    #[must_use]
    pub fn in_directory(directory: &Path) -> (Self, Vec<StoreError>) {
        Self::load(&Directories {
            config: directory.to_owned(),
            data: directory.to_owned(),
            state: directory.to_owned(),
            bookmarks: None,
        })
    }

    fn load(directories: &Directories) -> (Self, Vec<StoreError>) {
        let Directories { data, state, .. } = directories;
        let mut errors = Vec::new();
        let files = Self {
            preferences: load(directories.config.join("preferences.toml"), &mut errors),
            projects: note(load_projects(directories), &mut errors),
            messages: load(data.join("messages.toml"), &mut errors),
            inputs: load(data.join("inputs.toml"), &mut errors),
            words: load(data.join("words.toml"), &mut errors),
            window: load(state.join("window.toml"), &mut errors),
            commit: load(state.join("commit.toml"), &mut errors),
        };
        (files, errors)
    }

    #[must_use]
    pub fn is_saved(&self) -> bool {
        self.preferences.is_saved()
            && self.projects.is_saved()
            && self.messages.is_saved()
            && self.inputs.is_saved()
            && self.words.is_saved()
            && self.window.is_saved()
            && self.commit.is_saved()
    }

    /// Write what has changed.
    ///
    /// # Errors
    ///
    /// The first failure, after trying every file.
    pub fn save(&self) -> Result<(), StoreError> {
        let results = [
            self.preferences.save(),
            self.projects.save(),
            self.messages.save(),
            self.inputs.save(),
            self.words.save(),
            self.window.save(),
            self.commit.save(),
        ];
        results.into_iter().collect()
    }
}

/// Load a file, and note what is wrong with it.
fn load<Value>(file: PathBuf, errors: &mut Vec<StoreError>) -> Stored<Value>
where
    Value: Clone + Default + DeserializeOwned + Serialize,
{
    note(Stored::load(file), errors)
}

/// Move the error to the others.
fn note<Loaded>(
    (loaded, error): (Loaded, Option<StoreError>),
    errors: &mut Vec<StoreError>,
) -> Loaded {
    errors.extend(error);
    loaded
}

/// Load the list of projects. The first time there is none, and the one of Gitg is copied.
fn load_projects(directories: &Directories) -> (Stored<Projects>, Option<StoreError>) {
    let file = directories.data.join("projects.toml");
    let bookmarks = directories.bookmarks.as_deref();
    let bookmarks = bookmarks.filter(|_| !file.exists());
    let (projects, error) = Stored::load(file);
    let imported = match bookmarks.map(read_bookmarks).transpose() {
        Ok(imported) => imported.unwrap_or_default().by_recency(),
        Err(error) => return (projects, Some(error)),
    };
    if !imported.is_empty() {
        projects.update(move |projects| {
            for project in &imported {
                projects.touch(project.path.as_ref(), project.opened);
            }
        });
    }
    (projects, error)
}

#[cfg(test)]
mod tests;
