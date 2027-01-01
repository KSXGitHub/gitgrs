use crate::{ActionError, Check, Template, Values};
use command_extra::CommandExtra;
use gitgrs_git::Repository;
use gitgrs_process::{Ending, forget_repository, run as run_program};
use gitgrs_worker::Cancel;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, process::Command};

/// What became of a command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finished {
    pub is_success: bool,
    /// How it ended, such as `exit status: 1`.
    pub status: String,
    /// What it printed on either stream.
    pub output: String,
}

impl Template {
    /// Run the command in the working directory, or in the git directory of a bare repository,
    /// and wait for it to end.
    ///
    /// # Errors
    ///
    /// If the command cannot be started, or the job is cancelled.
    pub fn run(
        &self,
        repository: &Repository,
        values: &Values,
        cancel: &Cancel,
    ) -> Result<Finished, ActionError> {
        let words = self.fill(values)?;
        let (program, arguments) = words.split_first().ok_or(ActionError::Empty)?;
        let mut command = Command::new(program)
            .with_args(arguments)
            .with_current_dir(repository.location().root());
        forget_repository(&mut command);
        for (name, value) in values.variables() {
            command = command.with_env(name, OsStr::from_bytes(value));
        }
        let ending = run_program(&mut command, Vec::new(), cancel);
        let ending = ending.map_err(|source| ActionError::Unstartable {
            program: program.to_string_lossy().into_owned(),
            source,
        })?;
        match ending {
            Ending::Cancelled => Err(ActionError::Cancelled),
            Ending::AskedOnTerminal => Err(ActionError::AskedOnTerminal),
            Ending::Exited { status, output } => Ok(Finished {
                is_success: status.success(),
                status: status.to_string(),
                output,
            }),
        }
    }
}

impl Check {
    /// Find out whether it is true.
    ///
    /// # Errors
    ///
    /// If there is a command that cannot be started, or the job is cancelled.
    pub fn run(
        &self,
        repository: &Repository,
        values: &Values,
        cancel: &Cancel,
    ) -> Result<bool, ActionError> {
        match self {
            Self::Known(is_true) => Ok(*is_true),
            Self::Command(command) => {
                let finished = command.run(repository, values, cancel)?;
                Ok(finished.is_success)
            }
        }
    }
}

#[cfg(test)]
mod tests;
