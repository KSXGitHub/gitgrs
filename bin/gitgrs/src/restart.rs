//! Starting this program once more, which is the only way to lose a variable without `unsafe`.

use command_extra::CommandExtra;
use std::{env, ffi::OsString, os::unix::process::CommandExt, process::Command};

/// Go on as the same program without `variables`, and with `argument` before its own if there
/// is one. This returns where that fails.
pub(crate) fn restart_without(variables: &[&str], argument: Option<OsString>) {
    let Ok(program) = env::current_exe() else {
        return;
    };
    let mut command = Command::new(program)
        .with_args(argument)
        .with_args(env::args_os().skip(1))
        .without_envs(variables);
    drop(command.exec());
}
