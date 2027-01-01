//! Running the hooks of a repository as `githooks(5)` describes.

use crate::{
    ChangeError, ChangeResult,
    process::{self, Ending},
};
use command_extra::CommandExtra;
use derive_more::{Display, Error, FromStr};
use gitgrs_git::Repository;
use gitgrs_worker::Cancel;
use gix::sec::Trust;
use std::{
    ffi::OsString,
    fmt,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

/// A hook that this program runs. It is displayed as the name of its file.
#[derive(Clone, Copy, Debug, Display, Eq, FromStr, Hash, PartialEq)]
#[display(rename_all = "kebab-case")]
#[from_str(rename_all = "kebab-case")]
pub enum HookName {
    PreCommit,
    PrepareCommitMsg,
    CommitMsg,
    PostCommit,
    PostCheckout,
    PostMerge,
    PrePush,
    /// It decides about a push in the repository that receives it.
    PreReceive,
    /// It decides about one reference of a push in the repository that receives it.
    Update,
    PostReceive,
    PostUpdate,
}

impl HookName {
    /// The hook that a file of this name is for.
    #[must_use]
    pub fn from_file_name(name: &str) -> Option<Self> {
        name.parse().ok()
    }

    /// Whether a push to the repository calls it. Such a hook runs in the git
    /// directory, and any other in the working directory.
    fn is_receiving(self) -> bool {
        matches!(
            self,
            Self::PreReceive | Self::Update | Self::PostReceive | Self::PostUpdate,
        )
    }
}

/// What a hook is called with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookCall {
    pub name: HookName,
    pub arguments: Vec<OsString>,
    pub input: Vec<u8>,
    /// On top of what every hook gets.
    pub environment: Vec<(OsString, OsString)>,
}

impl HookCall {
    #[must_use]
    pub fn new<Argument: Into<OsString>>(
        name: HookName,
        arguments: impl IntoIterator<Item = Argument>,
    ) -> Self {
        Self {
            name,
            arguments: arguments.into_iter().map(Into::into).collect(),
            input: Vec::new(),
            environment: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HookOutcome {
    /// There is none, or it is not executable.
    Absent,
    /// It ended with the status zero.
    Passed {
        /// What it printed on either stream.
        output: String,
    },
    Failed(HookFailure),
}

/// A hook ended with another status than zero.
#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
#[display("the {hook} hook failed{}", Printed(output))]
pub struct HookFailure {
    pub hook: HookName,
    /// What it printed on either stream.
    pub output: String,
}

struct Printed<'text>(&'text str);

impl fmt::Display for Printed<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.trim() {
            "" => Ok(()),
            output => write!(formatter, ":\n{output}"),
        }
    }
}

impl HookOutcome {
    /// For a hook that can stop an operation.
    pub fn into_result(self) -> Result<(), HookFailure> {
        match self {
            Self::Absent | Self::Passed { .. } => Ok(()),
            Self::Failed(failure) => Err(failure),
        }
    }
}

/// The variables that name a repository. This program may have inherited some that
/// name another one.
const REPOSITORY_VARIABLES: [&str; 8] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_NAMESPACE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_WORK_TREE",
];

/// Run a hook and wait for it to end.
///
/// A repository that belongs to another user runs none, because that user would
/// decide what this one runs.
pub fn run_hook(
    repository: &Repository,
    call: HookCall,
    cancel: &Cancel,
) -> ChangeResult<HookOutcome> {
    let local = repository.local();
    let work_dir = local.workdir().filter(|_| !call.name.is_receiving());
    let directory = absolute(&local, work_dir.unwrap_or(local.git_dir()));
    let Some(path) = find(&local, &directory, call.name)? else {
        return Ok(HookOutcome::Absent);
    };
    let mut command = Command::new(&path);
    describe(&mut command, &local, &directory, &call);
    let ending = match process::run(&mut command, call.input.clone(), cancel) {
        // A script without an interpreter line is one for the shell.
        Err(error) if error.raw_os_error() == Some(rustix::io::Errno::NOEXEC.raw_os_error()) => {
            let mut shell = Command::new("sh").with_arg(&path);
            describe(&mut shell, &local, &directory, &call);
            process::run(&mut shell, call.input, cancel)
        }
        ending => ending,
    };
    match ending.map_err(ChangeError::file(&path))? {
        Ending::Cancelled => Err(ChangeError::Cancelled),
        Ending::Exited {
            is_success: true,
            output,
        } => Ok(HookOutcome::Passed { output }),
        Ending::Exited {
            is_success: false,
            output,
        } => Ok(HookOutcome::Failed(HookFailure {
            hook: call.name,
            output,
        })),
    }
}

/// Run a hook that reports on something already done, which its failure cannot
/// stop any more.
pub(crate) fn run_afterwards(
    repository: &Repository,
    call: HookCall,
    cancel: &Cancel,
) -> HookOutcome {
    let hook = call.name;
    run_hook(repository, call, cancel).unwrap_or_else(|error| {
        HookOutcome::Failed(HookFailure {
            hook,
            output: error.to_string(),
        })
    })
}

fn absolute(local: &gix::Repository, path: &Path) -> PathBuf {
    local.current_dir().join(path)
}

fn find(
    local: &gix::Repository,
    directory: &Path,
    name: HookName,
) -> ChangeResult<Option<PathBuf>> {
    if local.git_dir_trust() != Trust::Full {
        return Ok(None);
    }
    let configured = local.config_snapshot().trusted_path("core.hooksPath")?;
    let path = match configured {
        Some(hooks) => directory.join(hooks),
        None => absolute(local, local.common_dir()).join("hooks"),
    }
    .join(name.to_string());
    let is_executable = path
        .metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0);
    Ok(is_executable.then_some(path))
}

fn describe(command: &mut Command, local: &gix::Repository, directory: &Path, call: &HookCall) {
    for variable in REPOSITORY_VARIABLES {
        command.env_remove(variable);
    }
    // Without the variable, a hook that changes to another repository finds that
    // one, so it is set only where the working directory does not say enough.
    let git_dir = absolute(local, local.git_dir());
    if git_dir != directory.join(".git") {
        command.env("GIT_DIR", git_dir);
    }
    command
        .args(&call.arguments)
        .current_dir(directory)
        .env("GIT_PREFIX", "")
        .envs(call.environment.iter().cloned());
}

#[cfg(test)]
mod tests;
