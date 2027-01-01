use command_extra::CommandExtra;
use std::{env, os::unix::process::CommandExt, process::Command};

/// What an AppImage tells the program in it.
const VARIABLES: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

/// Start this program once more without the variables of an AppImage, if there are any.
///
/// The programs that it starts would inherit them, and zsh gives every program that it runs the
/// name in `ARGV0`. A variable can only be removed here with `unsafe`.
pub(crate) fn forget() {
    if VARIABLES.iter().find_map(env::var_os).is_none() {
        return;
    }
    let Ok(program) = env::current_exe() else {
        return;
    };
    let mut command = Command::new(program)
        .with_args(env::args_os().skip(1))
        .without_envs(VARIABLES);
    // This program goes on with the variables where that fails.
    drop(command.exec());
}
