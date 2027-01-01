use close_fds::set_fds_cloexec;
use command_extra::CommandExtra;
use std::{env, os::unix::process::CommandExt, process::Command};

/// What an AppImage tells the program in it.
const VARIABLES: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

const AFTER_STDERR: i32 = 3;

/// Keep what an AppImage gives to this program from the programs that it starts.
pub(crate) fn keep_to_itself() {
    if VARIABLES.iter().find_map(env::var_os).is_some() {
        start_without_variables();
    }
    // The AppImage stays mounted for as long as a program has one of its descriptors.
    set_fds_cloexec(AFTER_STDERR, &[]);
}

/// Start this program once more. It can only remove its own variables with `unsafe`.
///
/// They would do harm: zsh gives every program that it runs the name in `ARGV0`.
fn start_without_variables() {
    let Ok(program) = env::current_exe() else {
        return;
    };
    let mut command = Command::new(program)
        .with_args(env::args_os().skip(1))
        .without_envs(VARIABLES);
    // This program goes on with the variables where that fails.
    drop(command.exec());
}
