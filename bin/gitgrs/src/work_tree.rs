use crate::restart::restart_without;
use std::{env, ffi::OsString};

const VARIABLE: &str = "GIT_WORK_TREE";

/// Turn `GIT_WORK_TREE` into an argument. It is for the repository that the program is started
/// for, and the git library would apply it to every other one as well.
pub(crate) fn take_out_of_environment() {
    let Some(directory) = env::var_os(VARIABLE) else {
        return;
    };
    let argument = (!directory.is_empty()).then(|| {
        let mut argument = OsString::from("--work-tree=");
        argument.push(directory);
        argument
    });
    restart_without(&[VARIABLE], argument);
}
