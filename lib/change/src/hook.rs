//! Running the hooks of a repository as `githooks(5)` describes.

use crate::{ChangeError, ChangeResult};
use command_extra::CommandExtra;
use derive_more::{Display, Error, FromStr};
use gitgrs_git::{CommitId, Repository};
use gitgrs_process::{Ending, forget_repository, run};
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
    /// It decides about a merge without conflicts before that becomes a commit.
    PreMergeCommit,
    PrepareCommitMsg,
    CommitMsg,
    PostCommit,
    PostCheckout,
    PostMerge,
    /// It is told which commit replaces which.
    PostRewrite,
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

    /// Tells the hook that a commit was amended.
    pub(crate) fn after_amend(old: CommitId, new: CommitId) -> Self {
        Self {
            input: format!("{old} {new}\n").into_bytes(),
            ..Self::new(HookName::PostRewrite, ["amend"])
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
    /// What two hooks that ran one after the other have to report.
    pub(crate) fn and(self, later: Self) -> Self {
        match (self, later) {
            (Self::Failed(first), Self::Failed(second)) => Self::Failed(HookFailure {
                hook: first.hook,
                output: format!("{}\n{second}", first.output.trim_end()),
            }),
            (failed @ Self::Failed(_), _) | (_, failed @ Self::Failed(_)) => failed,
            (Self::Absent, other) | (other, Self::Absent) => other,
            (Self::Passed { output }, Self::Passed { output: more }) => Self::Passed {
                output: [output, more].concat(),
            },
        }
    }

    /// For a hook that can stop an operation.
    pub fn into_result(self) -> Result<(), HookFailure> {
        match self {
            Self::Absent | Self::Passed { .. } => Ok(()),
            Self::Failed(failure) => Err(failure),
        }
    }
}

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
    let ending = match run(&mut command, call.input.clone(), cancel) {
        // A script without an interpreter line is one for the shell.
        Err(error) if error.raw_os_error() == Some(rustix::io::Errno::NOEXEC.raw_os_error()) => {
            let mut shell = Command::new("sh").with_arg(&path);
            describe(&mut shell, &local, &directory, &call);
            run(&mut shell, call.input, cancel)
        }
        ending => ending,
    };
    match ending.map_err(ChangeError::file(&path))? {
        Ending::Cancelled => Err(ChangeError::Cancelled),
        Ending::AskedOnTerminal => Ok(HookOutcome::Failed(HookFailure {
            hook: call.name,
            output: "The hook asks for something on a terminal, and has none here.".to_owned(),
        })),
        Ending::Exited { status, output } if status.success() => Ok(HookOutcome::Passed { output }),
        Ending::Exited { output, .. } => Ok(HookOutcome::Failed(HookFailure {
            hook: call.name,
            output,
        })),
    }
}

/// Whether the repository has a hook that would run.
pub(crate) fn is_there(local: &gix::Repository, name: HookName) -> ChangeResult<bool> {
    let directory = absolute(local, local.workdir().unwrap_or(local.git_dir()));
    Ok(find(local, &directory, name)?.is_some())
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
    forget_repository(command);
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
