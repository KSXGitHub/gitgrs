use crate::{CommitState, Messages, Preferences, Projects, StoreError, Stored, WindowState};
use etcetera::{BaseStrategy, HomeDirError, base_strategy::Xdg};
use std::path::{Path, PathBuf};

/// Everything that is kept in files.
pub struct Files {
    pub preferences: Stored<Preferences>,
    pub projects: Stored<Projects>,
    pub messages: Stored<Messages>,
    pub window: Stored<WindowState>,
    pub commit: Stored<CommitState>,
}

/// Where the files are.
struct Directories {
    config: PathBuf,
    data: PathBuf,
    state: PathBuf,
}

impl Files {
    /// Load the files of the user, along with an error for each that is broken.
    ///
    /// # Errors
    ///
    /// If the home directory of the user is not known.
    pub fn of_user() -> Result<(Self, Vec<StoreError>), HomeDirError> {
        let strategy = Xdg::new()?;
        let config = strategy.config_dir();
        let of_app = |directory: PathBuf| directory.join("gitgrs");
        let directories = Directories {
            data: of_app(strategy.data_dir()),
            state: of_app(strategy.state_dir().unwrap_or_else(|| strategy.data_dir())),
            config: of_app(config),
        };
        Ok(Self::load(&directories))
    }

    /// Keep every file in one directory.
    #[must_use]
    pub fn in_directory(directory: &Path) -> (Self, Vec<StoreError>) {
        Self::load(&Directories {
            config: directory.to_owned(),
            data: directory.to_owned(),
            state: directory.to_owned(),
        })
    }

    fn load(directories: &Directories) -> (Self, Vec<StoreError>) {
        let Directories {
            config,
            data,
            state,
        } = directories;
        let (preferences, preferences_error) = Stored::load(config.join("preferences.toml"));
        let (projects, projects_error) = Stored::load(data.join("projects.toml"));
        let (messages, messages_error) = Stored::load(data.join("messages.toml"));
        let (window, window_error) = Stored::load(state.join("window.toml"));
        let (commit, commit_error) = Stored::load(state.join("commit.toml"));
        let files = Self {
            preferences,
            projects,
            messages,
            window,
            commit,
        };
        let errors = [
            preferences_error,
            projects_error,
            messages_error,
            window_error,
            commit_error,
        ];
        (files, errors.into_iter().flatten().collect())
    }

    #[must_use]
    pub fn is_saved(&self) -> bool {
        self.preferences.is_saved()
            && self.projects.is_saved()
            && self.messages.is_saved()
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
            self.window.save(),
            self.commit.save(),
        ];
        results.into_iter().collect()
    }
}
