//! What the tests of several modules share.

pub(crate) use faults::{Broken, Faults};
pub(crate) use random::{PATHS, random_branches, random_edits};

mod fail_as_planned;
mod faults;
mod random;

use bstr::ByteSlice;
use command_extra::CommandExtra;
use gitgrs_fixture::Fixture;
use gitgrs_git::{BranchName, CommitId, RefName, RepoPath, Repository};
use gix::ObjectId;
use std::{
    fmt::Write,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) fn open(fixture: &Fixture) -> Repository {
    Repository::open(fixture.path()).expect("open the fixture")
}

/// An empty repository that does not depend on the configuration of whoever runs the
/// tests, which the crate reads and the git of a fixture does not.
pub(crate) fn new_fixture() -> Fixture {
    let fixture = Fixture::new();
    for (key, value) in [
        ("commit.gpgSign", "false"),
        ("gpg.format", "openpgp"),
        ("core.checkStat", "default"),
        ("core.trustCTime", "true"),
    ] {
        fixture.git(["config", key, value]);
    }
    fixture
}

/// Create a repository inside of the fixture.
pub(crate) fn nest(fixture: &Fixture, name: &str) -> PathBuf {
    let path = fixture.join(name);
    fs::create_dir_all(&path).expect("create a directory");
    for arguments in [
        ["init", "--quiet", "."],
        ["config", "user.name", "A U Thor"],
        ["config", "user.email", "author@example.com"],
    ] {
        fixture.git_in(&path, arguments);
    }
    path
}

/// `main` and `theirs` disagree on `out/b`, which the sparse checkout leaves out.
pub(crate) fn conflicting_outside_of_the_sparse_checkout() -> Fixture {
    let fixture = new_fixture();
    fixture.write("in/a", "1\n");
    fixture.commit_file("out/b", "1\n", "first");
    fixture.git(["switch", "--quiet", "--create", "theirs"]);
    fixture.commit_file("out/b", "2\n", "theirs");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("out/b", "3\n", "ours");
    fixture.git(["sparse-checkout", "set", "in"]);
    fixture
}

pub(crate) fn branch(name: &str) -> BranchName {
    BranchName::new(name).expect("a valid branch name")
}

pub(crate) fn commit_id(hex: &str) -> CommitId {
    ObjectId::from_hex(hex.as_bytes())
        .expect("the id of a commit")
        .into()
}

/// The commit that a revision names.
pub(crate) fn revision(fixture: &Fixture, name: &str) -> CommitId {
    commit_id(&fixture.git(["rev-parse", "--verify", name]))
}

pub(crate) fn ref_name(name: &str) -> RefName {
    RefName::new(name).expect("a valid name of a reference")
}

pub(crate) fn paths(names: &[&str]) -> Vec<RepoPath> {
    names.iter().map(|name| RepoPath::from(*name)).collect()
}

/// Who wrote each entry of a log, and its message, the oldest first.
pub(crate) fn log(fixture: &Fixture, name: &str) -> Vec<String> {
    let log = fs::read_to_string(fixture.join(".git/logs").join(name)).expect("read a log");
    log.lines()
        .map(|line| {
            let (entry, message) = line.split_once('\t').expect("a message");
            let who_and_when = entry.splitn(3, ' ').last().expect("a person");
            let (who, _) = who_and_when.split_once("> ").expect("a date");
            format!("{who}>\t{message}")
        })
        .collect()
}

/// Every file of the working directory with its mode and its content.
pub(crate) fn files(root: &Path) -> String {
    let mut listing = String::new();
    let mut directories = vec![root.to_owned()];
    let mut paths: Vec<PathBuf> = Vec::new();
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).expect("list a directory") {
            let entry = entry.expect("read a directory");
            if entry.file_name() == ".git" {
                continue;
            }
            paths.push(entry.path());
            if entry.file_type().expect("the type of a file").is_dir() {
                directories.push(entry.path());
            }
        }
    }
    paths.sort();
    for path in paths {
        let metadata = path.symlink_metadata().expect("the metadata of a file");
        let name = path.strip_prefix(root).expect("a path below the root");
        let description = if metadata.is_dir() {
            "directory".to_owned()
        } else if metadata.is_symlink() {
            format!("link to {}", path.read_link().expect("a link").display())
        } else {
            let content = fs::read(&path).expect("read a file");
            let mode = metadata.permissions().mode() & 0o777;
            format!("{mode:o} {:?}", content.as_bstr())
        };
        writeln!(listing, "{}: {description}", name.display()).expect("write to a string");
    }
    listing
}

/// What git says about a repository: its branch, its status, its index and its files.
pub(crate) fn snapshot(fixture: &Fixture, root: &Path) -> String {
    let git = |arguments: &[&str]| fixture.git_in(root, arguments);
    let status = git(&[
        "status",
        "--porcelain=v2",
        "--branch",
        "--untracked-files=all",
        "--ignored",
    ]);
    let index = git(&["ls-files", "--stage"]);
    format!("{status}\n{index}\n{}\n", files(root))
}

/// The [`snapshot`] of a repository, and the log of its `HEAD`.
pub(crate) fn state(fixture: &Fixture, root: &Path) -> String {
    let log = fs::read_to_string(root.join(".git/logs/HEAD")).unwrap_or_default();
    format!("{}{log}", snapshot(fixture, root))
}

/// A copy of the whole fixture, to let git do there what the crate does here.
pub(crate) fn copy(fixture: &Fixture, destination: &Fixture) {
    let status = Command::new("cp")
        .with_arg("--archive")
        .with_arg(fixture.join("."))
        .with_arg(destination.path())
        .status()
        .expect("run cp");
    assert!(status.success());
}

/// Numbers that look random and are the same in every run.
pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// A number below `sides`.
    pub(crate) fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let number = usize::try_from(self.0 >> 33).expect("a small number");
        number.checked_rem(sides).expect("a die with sides")
    }

    pub(crate) fn pick<'items, Item>(&mut self, items: &'items [Item]) -> &'items Item {
        &items[self.roll(items.len())]
    }
}
