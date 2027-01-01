use crate::support::program;
use command_extra::CommandExtra;
use gitgrs_fixture::{Fixture, isolation};
use std::env;

/// Where a program built for a measurement of coverage writes what it ran. Without
/// it, the program writes into the current directory.
const PROFILE: &str = "LLVM_PROFILE_FILE";

/// The configuration of whoever runs the tests may name a user, which hides that
/// an operation fails without one.
#[test]
fn what_writes_reflogs_works_without_any_configuration() {
    let home = Fixture::empty_directory();
    let path = env::var_os("PATH").expect("tests run with a path");
    let tests = env::current_exe().expect("the path of this program");
    let output = program(tests.to_str().expect("a path of cargo's"))
        .with_no_env()
        .with_envs(isolation())
        .with_env("HOME", home.path())
        .with_env("PATH", path)
        .with_envs(env::var_os(PROFILE).map(|file| (PROFILE, file)))
        .with_args(["clone::", "submodule::", "unconfigured::"])
        .output()
        .expect("run the tests");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("unconfigured::"), "{text}");
}
