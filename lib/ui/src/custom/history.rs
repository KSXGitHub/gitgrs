//! What the user has entered for an action before.

use crate::{
    disk::{Existing, write_file},
    env::Env,
    notice::Notice,
    user::User,
};
use gitgrs_custom_action::InputHistory;
use gitgrs_settings::remember_input;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Where the inputs of one action are kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Keeper {
    Nobody,
    /// The files of this program, under this name.
    Settings(String),
    File(PathBuf),
}

impl Keeper {
    /// `action` is a name that no other action has. A file of the user is named from the
    /// working directory or from the home directory.
    pub(super) fn new(
        history: &InputHistory,
        action: String,
        directory: &Path,
        user: &User,
    ) -> Self {
        match history {
            InputHistory::Forgotten => Self::Nobody,
            InputHistory::Kept => Self::Settings(action),
            InputHistory::File(file) if file.starts_with("~/") => Self::File(user.expand(file)),
            InputHistory::File(file) => Self::File(directory.join(file)),
        }
    }

    /// The inputs, the newest last. It may read a file, so that only a job may call it.
    pub(super) fn read(&self, settings: &gitgrs_settings::Files) -> io::Result<Vec<String>> {
        match self {
            Self::Nobody => Ok(Vec::new()),
            Self::Settings(action) => Ok(settings.inputs.get().of(action).to_vec()),
            Self::File(file) => read_lines(file),
        }
    }

    pub(super) fn remember(self, input: String, env: &mut Env<'_>) {
        match self {
            Self::Nobody => {}
            Self::Settings(action) => {
                let inputs = &env.files.inputs;
                inputs.update(move |inputs| inputs.remember(action.clone(), &input));
            }
            Self::File(file) => {
                let job = env.spawner.spawn(move |_, _| {
                    let added = add_line(&file, &input);
                    added
                        .map(|()| crate::operation::Outcome::default())
                        .map_err(|error| {
                            let reason = format!("{}: {error}", file.display());
                            Notice::error("The input could not be remembered", &reason)
                        })
                });
                env.emit(crate::env::Effect::Await(job));
            }
        }
    }
}

fn read_lines(file: &Path) -> io::Result<Vec<String>> {
    match fs::read(file) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            Ok(text.lines().map(str::to_owned).collect())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Add a line to a file, which is written whole or not at all.
fn add_line(file: &Path, input: &str) -> io::Result<()> {
    let mut lines = read_lines(file)?;
    remember_input(&mut lines, input);
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)?;
    }
    write_file(file, Existing::Replace, |new| {
        for line in &lines {
            writeln!(new, "{line}")?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
