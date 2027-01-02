use bstr::ByteSlice;
use gitgrs_change::{HookName, run_hook};
use gitgrs_git::Repository;
use gitgrs_remote::{HookCall, HookOutcome, HookRunner};
use gitgrs_worker::Cancel;
use std::{borrow::Cow, io};

/// Runs the hooks that a push calls until it is cancelled.
pub(super) struct Hooks {
    /// The repository that is pushed from. Its git directory does not say which working
    /// directory its hooks run in.
    pub(super) repository: Repository,
    pub(super) cancel: Cancel,
}

impl HookRunner for Hooks {
    fn run(&self, call: &HookCall) -> io::Result<HookOutcome> {
        let Some(name) = HookName::from_file_name(call.name) else {
            return Ok(HookOutcome::absent());
        };
        let repository = if call.git_dir == self.repository.location().git_dir {
            self.repository.clone()
        } else {
            Repository::open(&call.git_dir).map_err(io::Error::other)?
        };
        let arguments = call
            .arguments
            .iter()
            .map(|argument| argument.to_os_str_lossy());
        let call = gitgrs_change::HookCall {
            input: call.input.to_vec(),
            ..gitgrs_change::HookCall::new(name, arguments.map(Cow::into_owned))
        };
        let outcome = run_hook(&repository, call, &self.cancel).map_err(io::Error::other)?;
        Ok(match outcome {
            gitgrs_change::HookOutcome::Absent => HookOutcome::absent(),
            gitgrs_change::HookOutcome::Passed { output } => HookOutcome {
                accepted: true,
                output: output.into(),
            },
            gitgrs_change::HookOutcome::Failed(failure) => HookOutcome {
                accepted: false,
                output: failure.output.into(),
            },
        })
    }
}

#[cfg(test)]
mod tests;
