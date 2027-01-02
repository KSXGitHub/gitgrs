use crate::restart::restart_without;
use close_fds::set_fds_cloexec;
use std::env;

/// What an AppImage tells the program in it.
const VARIABLES: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

const AFTER_STDERR: i32 = 3;

/// Keep what an AppImage gives to this program from the programs that it starts.
pub(crate) fn keep_to_itself() {
    if VARIABLES.iter().find_map(env::var_os).is_some() {
        // They would do harm: zsh gives every program that it runs the name in `ARGV0`.
        restart_without(&VARIABLES, None);
    }
    // The AppImage stays mounted for as long as a program has one of its descriptors.
    set_fds_cloexec(AFTER_STDERR, &[]);
}
