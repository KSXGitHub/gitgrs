pub use agent::start_agent;
pub use daemon::Daemon;
pub use http::{HttpServer, Options, Refusal, encode_base64};
pub use prompt::Script;
pub use ssh::{Runs, SshOptions, SshServer, new_key};

use command_extra::CommandExtra;
use gitgrs_fixture::{Fixture, isolation};
use gitgrs_git::{RefName, RemoteName, Repository};
use gitgrs_remote::{
    Credentials, Environment, HookCall, HookOutcome, HookRunner, NoPrompt, Prompt, PushOptions,
    PushReport, PushSpec, RemoteResult, Session,
};
use std::{
    ffi::OsStr,
    fs::{self, Permissions},
    io::{self, Write},
    iter,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
};

mod agent;
mod daemon;
mod http;
mod prompt;
mod ssh;

/// A program that does not see the configuration of whoever runs the tests.
pub fn program(name: &str) -> Command {
    Command::new(name).with_envs(isolation())
}

/// A session that asks nobody and sees none of the variables of whoever runs the
/// tests, apart from the path to the programs.
pub fn session() -> Session {
    session_with(NoPrompt)
}

pub fn session_with(prompt: impl Prompt + 'static) -> Session {
    Session {
        environment: environment([]),
        ..Session::new(Credentials::new(prompt))
    }
}

pub fn environment<const COUNT: usize>(variables: [(&str, String); COUNT]) -> Environment {
    let path = std::env::var("PATH").expect("tests run with a path");
    variables.into_iter().chain([("PATH", path)]).collect()
}

pub fn origin() -> RemoteName {
    RemoteName::new("origin").expect("a valid name")
}

pub fn ref_name(name: &str) -> RefName {
    RefName::new(name).expect("a valid name")
}

pub fn open(fixture: &Fixture) -> Repository {
    Repository::open(fixture.path()).expect("the fixture is a repository")
}

/// A new repository whose remote `origin` is at `url`.
pub fn follower(url: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.git(["remote", "add", "origin", url]);
    // Since version 2.48, git adds `refs/remotes/origin/HEAD` otherwise.
    fixture.git(["config", "remote.origin.followRemoteHEAD", "never"]);
    fixture
}

/// Push to a remote that has one URL.
pub fn push(
    repository: &Repository,
    remote: &RemoteName,
    specs: &[PushSpec],
    options: &PushOptions,
    session: &Session,
) -> RemoteResult<PushReport> {
    let mut attempts = gitgrs_remote::push(repository, remote, specs, options, session)?;
    attempts.remove(0).outcome
}

/// The refs of a repository, one per line, as `name id`.
pub fn refs(fixture: &Fixture) -> String {
    fixture.git(["for-each-ref", "--format=%(refname) %(objectname)"])
}

/// An empty repository without a working directory.
pub fn bare() -> Fixture {
    let fixture = Fixture::empty_directory();
    fixture.git(["init", "--quiet", "--bare", "--initial-branch=main"]);
    fixture
}

/// How many packs of a repository have a keep file, with which no better pack
/// replaces them.
pub fn kept_packs(git_dir: &Path) -> usize {
    let Ok(files) = fs::read_dir(git_dir.join("objects/pack")) else {
        return 0;
    };
    files
        .map(|file| file.expect("read the directory"))
        .map(|file| file.path())
        .filter(|path| path.extension() == Some(OsStr::new("keep")))
        .count()
}

/// Bytes that do not compress.
pub fn noise(length: usize) -> Vec<u8> {
    let mut state = 1_u64;
    let bytes = iter::repeat_with(|| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        state.to_le_bytes()[7]
    });
    bytes.take(length).collect()
}

pub fn object_id(hex: &str) -> gix::ObjectId {
    hex.parse().expect("an object id")
}

/// Runs hooks the way that git does, as far as the tests need it.
pub struct Hooks;

impl Hooks {
    pub fn install(directory: &Path, name: &str, body: &str) {
        let path = directory.join(name);
        fs::create_dir_all(directory).expect("create the directory of the hooks");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write the hook");
        fs::set_permissions(&path, Permissions::from_mode(0o755)).expect("make it executable");
    }
}

impl HookRunner for Hooks {
    fn run(&self, call: &HookCall) -> io::Result<HookOutcome> {
        let path = call.git_dir.join("hooks").join(call.name);
        if !path.exists() {
            return Ok(HookOutcome::absent());
        }
        let arguments = call.arguments.iter().map(ToString::to_string);
        let mut child = Command::new(path)
            .with_args(arguments)
            .with_current_dir(&call.directory)
            .with_stdin(Stdio::piped())
            .with_stdout(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .take()
            .expect("the input is a pipe")
            .write_all(&call.input)
            .or_else(|error| match error.kind() {
                io::ErrorKind::BrokenPipe => Ok(()),
                _ => Err(error),
            })?;
        let output = child.wait_with_output()?;
        Ok(HookOutcome {
            accepted: output.status.success(),
            output: output.stdout.into(),
        })
    }
}
