use crate::{RemoteError, RemoteResult};
use gix::bstr::BString;
use std::{io, path::PathBuf};

/// Runs the hooks that the user installed in a repository.
///
/// Pushing to another machine calls `pre-push` alone. Pushing to a repository on
/// this machine also calls the hooks that receive a push there.
pub trait HookRunner: Send + Sync {
    /// Run the hook, or accept without any output if there is none.
    ///
    /// # Errors
    ///
    /// An error means that the hook is there but cannot be run.
    fn run(&self, call: &HookCall) -> io::Result<HookOutcome>;
}

/// A hook to run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookCall {
    /// The repository that the hook belongs to.
    pub git_dir: PathBuf,
    /// Where the hook runs.
    pub directory: PathBuf,
    /// The name of its file, such as `pre-push`.
    pub name: &'static str,
    pub arguments: Vec<BString>,
    pub input: BString,
}

/// What a hook did.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookOutcome {
    /// Whether the hook exited with the status zero.
    pub accepted: bool,
    /// What it wrote to its output and to its error output.
    pub output: BString,
}

impl HookOutcome {
    /// The outcome of a hook that does not exist.
    #[must_use]
    pub fn absent() -> Self {
        Self {
            accepted: true,
            output: BString::default(),
        }
    }
}

pub(crate) fn run(runner: Option<&dyn HookRunner>, call: &HookCall) -> RemoteResult<HookOutcome> {
    let Some(runner) = runner else {
        return Ok(HookOutcome::absent());
    };
    runner.run(call).map_err(|source| RemoteError::Hook {
        hook: call.name,
        source,
    })
}
