//! Temporary git repositories, web servers and X servers for the tests.
//!
//! The repositories are built by the `git` command, so that a test compares this program with
//! git itself. Only a `[dev-dependencies]` section may name this crate.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test that cannot build its fixture has to fail"
)]

pub use web_server::{WebAnswer, WebRequest, WebServer};
pub use x_server::XServer;

use command_extra::CommandExtra;
use std::{
    cell::Cell,
    ffi::OsStr,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

mod web_server;
mod x_server;

/// The date of the first commit. Each later one is a minute after the last.
const EPOCH: u32 = 1_700_000_000;
const TICK: u32 = 60;

/// A repository with a working directory, deleted when this is dropped.
///
/// No configuration outside it applies, and its commits have fixed dates, so the
/// same steps give the same ids.
#[derive(Debug)]
pub struct Fixture {
    directory: TempDir,
    clock: Cell<u32>,
}

impl Fixture {
    /// An empty repository on the unborn branch `main`.
    #[must_use]
    pub fn new() -> Self {
        let fixture = Self::empty_directory();
        fixture.git(["init", "--quiet", "--initial-branch=main"]);
        fixture.git(["config", "user.name", "A U Thor"]);
        fixture.git(["config", "user.email", "author@example.com"]);
        fixture
    }

    /// A directory that is no repository yet.
    #[must_use]
    pub fn empty_directory() -> Self {
        let directory = tempfile::Builder::new()
            .prefix("gitgrs-")
            .tempdir()
            .expect("create a temporary directory");
        Self {
            directory,
            clock: Cell::new(EPOCH),
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        self.directory.path()
    }

    #[must_use]
    pub fn join(&self, path: impl AsRef<Path>) -> PathBuf {
        self.path().join(path)
    }

    /// Run git here, and return what it printed without the final newline.
    pub fn git<Argument: AsRef<OsStr>>(
        &self,
        arguments: impl IntoIterator<Item = Argument>,
    ) -> String {
        self.git_in(self.path(), arguments)
    }

    /// Run git in `directory`, with the clock and the isolation of this fixture.
    pub fn git_in<Argument: AsRef<OsStr>>(
        &self,
        directory: &Path,
        arguments: impl IntoIterator<Item = Argument>,
    ) -> String {
        let output = self.try_git_in(directory, arguments);
        assert!(
            output.status.success(),
            "git failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        String::from_utf8_lossy(&output.stdout)
            .trim_end_matches('\n')
            .to_owned()
    }

    /// Run git in `directory` and return its output whether or not it succeeded.
    pub fn try_git_in<Argument: AsRef<OsStr>>(
        &self,
        directory: &Path,
        arguments: impl IntoIterator<Item = Argument>,
    ) -> Output {
        let date = format!("{} +0700", self.clock.get());
        Command::new("git")
            .with_current_dir(directory)
            .with_args(arguments)
            .with_envs(isolation())
            .with_env("GIT_AUTHOR_DATE", &date)
            .with_env("GIT_COMMITTER_DATE", &date)
            .output()
            .expect("run git, which the tests need")
    }

    /// Write a file, along with any directory it needs.
    pub fn write(&self, path: impl AsRef<Path>, content: impl AsRef<[u8]>) {
        let path = self.join(path);
        let parent = path.parent().expect("a file has a directory");
        fs::create_dir_all(parent).expect("create the directory");
        fs::write(path, content).expect("write the file");
    }

    /// Make a named pipe, which keeps a program waiting that opens it.
    pub fn make_pipe(&self, path: impl AsRef<Path>) {
        let status = Command::new("mkfifo").with_arg(self.join(path)).status();
        assert!(status.expect("run mkfifo").success(), "make a pipe");
    }

    #[must_use]
    pub fn read(&self, path: impl AsRef<Path>) -> Vec<u8> {
        fs::read(self.join(path)).expect("read the file")
    }

    /// Commit everything in the working directory and return the commit's id.
    pub fn commit(&self, message: &str) -> String {
        self.clock.set(self.clock.get().saturating_add(TICK));
        self.git(["add", "--all"]);
        self.git(["commit", "--quiet", "--allow-empty", "--message", message]);
        self.git(["rev-parse", "HEAD"])
    }

    /// Write one file and commit it.
    pub fn commit_file(
        &self,
        path: impl AsRef<Path>,
        content: impl AsRef<[u8]>,
        message: &str,
    ) -> String {
        self.write(path, content);
        self.commit(message)
    }

    /// Write these bytes as a commit, even if git would not write one like it, and return its id.
    /// No ref leads to it.
    pub fn write_commit(&self, bytes: impl AsRef<[u8]>) -> String {
        let directory = TempDir::new().expect("make a directory");
        let path = directory.path().join("commit");
        fs::write(&path, bytes).expect("write the file");
        let arguments = ["hash-object", "-t", "commit", "--literally", "-w"].map(AsRef::as_ref);
        self.git(arguments.into_iter().chain([path.as_os_str()]))
    }

    /// Replace the signatures of the commit at `HEAD` by these, which git need not be able to
    /// write, and return the id of the new commit.
    pub fn sign(&self, author: &str, committer: &str) -> String {
        let commit = self.git(["cat-file", "commit", "HEAD"]);
        let (header, message) = commit.split_once("\n\n").unwrap_or((&commit, ""));
        let lines = header.lines().map(|line| match line.split_once(' ') {
            Some(("author", _)) => format!("author {author}\n"),
            Some(("committer", _)) => format!("committer {committer}\n"),
            _ => format!("{line}\n"),
        });
        let header: String = lines.collect();
        let commit = self.write_commit(format!("{header}\n{message}\n"));
        self.git(["reset", "--quiet", "--soft", &commit]);
        commit
    }

    /// Install an executable hook, whose script runs in `sh`.
    pub fn hook(&self, name: &str, script: &str) {
        let git_dir = Some(self.join(".git")).filter(|path| path.exists());
        let git_dir = git_dir.unwrap_or_else(|| self.path().to_owned());
        let path = git_dir.join("hooks").join(name);
        self.write(&path, format!("#!/bin/sh\n{script}\n"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make it executable");
    }
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

/// The environment that keeps git from reading the configuration of whoever runs
/// the tests. A test that starts a program hands it these as well.
#[must_use]
pub fn isolation() -> [(&'static str, &'static str); 6] {
    [
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_EDITOR", "true"),
        ("LC_ALL", "C.UTF-8"),
        ("TZ", "UTC-7"),
    ]
}
