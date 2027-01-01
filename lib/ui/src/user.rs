use gitgrs_change::{ChangeResult, UserConfig};
use gitgrs_spelling::Places;
use gitgrs_trash::Trash;
use std::{
    env,
    path::{Path, PathBuf},
};

/// Whose files the window shows at first, and who signs the commits.
#[derive(Clone, Debug)]
pub(crate) struct User {
    pub(crate) home: PathBuf,
    /// The configuration file of git, unless it is the one that git would choose.
    pub(crate) config_file: Option<PathBuf>,
    /// Nothing if the home directory is not known.
    pub(crate) trash: Option<Trash>,
    pub(crate) dictionaries: Places,
}

impl User {
    /// Whoever runs this program.
    pub(crate) fn current() -> Self {
        Self {
            home: env::home_dir().unwrap_or_else(|| PathBuf::from("/")),
            config_file: None,
            trash: Trash::of_user().ok(),
            dictionaries: Places::of_user(),
        }
    }

    /// It looks at files, so that only a job may call it.
    pub(crate) fn config(&self) -> ChangeResult<UserConfig> {
        match &self.config_file {
            Some(file) => Ok(UserConfig::at(file.clone())),
            None => UserConfig::of_user(),
        }
    }

    /// The path with the home directory as `~`.
    pub(crate) fn abbreviate(&self, path: &Path) -> String {
        let path = match path.strip_prefix(&self.home) {
            Ok(below) if below.as_os_str().is_empty() => PathBuf::from("~"),
            Ok(below) => Path::new("~").join(below),
            Err(_) => path.to_owned(),
        };
        path.to_string_lossy().into_owned()
    }

    /// Undo [`Self::abbreviate`]. A path that starts nowhere starts in the home directory.
    pub(crate) fn expand(&self, text: &str) -> PathBuf {
        match text.strip_prefix('~') {
            Some(below) if below.is_empty() || below.starts_with('/') => {
                self.home.join(below.trim_start_matches('/'))
            }
            _ => self.home.join(text),
        }
    }
}

#[cfg(test)]
mod tests;
