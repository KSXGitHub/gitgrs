//! What the user has entered for an action before.

use crate::{env::Env, notice::Notice, user::User};
use gitgrs_custom_action::InputHistory;
use gitgrs_settings::latest_inputs;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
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
                            Notice::warning("The input could not be remembered", &reason)
                        })
                });
                env.emit(crate::env::Effect::Await(job));
            }
        }
    }
}

fn read_lines(file: &Path) -> io::Result<Vec<String>> {
    match fs::read(file) {
        Ok(bytes) => Ok(latest_inputs(String::from_utf8_lossy(&bytes).lines())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Add a line to a file of the user, in which nothing else changes.
fn add_line(file: &Path, input: &str) -> io::Result<()> {
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)?;
    }
    let mut options = File::options();
    let mut file = options.create(true).read(true).append(true).open(file)?;
    let mut last = *b"\n";
    if file.metadata()?.len() > 0 {
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
    }
    let end = if last == *b"\n" { "" } else { "\n" };
    // One call, so that the lines of two programs do not mix.
    file.write_all(format!("{end}{input}\n").as_bytes())
}

#[cfg(test)]
mod tests;
