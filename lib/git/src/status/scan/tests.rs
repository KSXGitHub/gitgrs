use super::Compare;
use crate::{ChangeKind, Repository, Status};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use gix::{
    error::Result,
    index::State,
    status::plumbing::index_as_worktree::traits::{
        CompareBlobs, FastEq, ReadData, read_data::Stream,
    },
};
use pretty_assertions::assert_eq;
use std::{
    fs::{self, Permissions},
    io::{self, ErrorKind, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

/// A file that cannot be read.
struct Broken(ErrorKind);

impl<'data> ReadData<'data> for Broken {
    fn read_blob(self) -> Result<&'data [u8]> {
        Err(gix::Error::from_error(io::Error::from(self.0)))
    }

    fn stream_worktree_file(self) -> Result<Stream<'data>> {
        Err(gix::Error::from_error(io::Error::from(self.0)))
    }
}

/// An index with one entry, whose file is as large as it was.
fn index() -> State {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let index = repository.local().index().expect("read the index");
    State::clone(&index)
}

#[test]
fn a_file_that_may_not_be_read_counts_as_changed() {
    let index = index();
    let entry = &index.entries()[0];
    let compare = |kind| {
        let mut compare = Compare {
            inner: FastEq,
            index: &index,
            root: Path::new("/"),
        };
        let size = u64::from(entry.stat.size);
        let result = compare.compare_blobs(entry, size, Broken(kind), &mut Vec::new());
        result.ok()
    };
    assert_eq!(compare(ErrorKind::PermissionDenied), Some(Some(())));
    assert_eq!(compare(ErrorKind::InvalidData), None, "it stays a failure");
}

/// Take all permissions from files, and give them back at the end.
struct Locked<'fixture>(&'fixture Fixture, &'static [&'static str]);

impl<'fixture> Locked<'fixture> {
    /// Nothing if the user may do everything.
    fn new(fixture: &'fixture Fixture, paths: &'static [&'static str]) -> Option<Self> {
        fixture.write("probe", "");
        let locked = Self(fixture, paths);
        locked.set(&["probe"], 0o000);
        let is_root = fs::read(fixture.join("probe")).is_ok();
        fs::remove_file(fixture.join("probe")).expect("remove the file");
        if is_root {
            let note = b"skipped, because root may read everything\n";
            io::stderr().write_all(note).expect("write a note");
            return None;
        }
        locked.set(paths, 0o000);
        Some(locked)
    }

    fn set(&self, paths: &[&str], mode: u32) {
        for path in paths {
            let permissions = Permissions::from_mode(mode);
            fs::set_permissions(self.0.join(path), permissions).expect("change the mode");
        }
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        self.set(self.1, 0o755);
    }
}

/// What git would write for a status.
fn porcelain(status: &Status) -> Vec<String> {
    let mut lines = Vec::new();
    for (changes, column) in [(&status.staged, 0), (&status.unstaged, 1)] {
        for change in changes {
            let letter = match change.kind() {
                ChangeKind::Added => 'A',
                ChangeKind::Deleted => 'D',
                _ => 'M',
            };
            let path = change.path().expect("it has one");
            let code = if column == 0 {
                format!("{letter} ")
            } else {
                format!(" {letter}")
            };
            lines.push(format!("{code} {path}"));
        }
    }
    let untracked = status.untracked.iter().filter_map(|change| change.path());
    lines.extend(untracked.map(|path| format!("?? {path}")));
    lines.sort();
    lines
}

#[test]
fn what_may_not_be_read_hides_nothing_else() {
    let fixture = Fixture::new();
    for path in [
        "changed",
        "private",
        "closed/in/file",
        "closed/other",
        "staged",
    ] {
        fixture.commit_file(path, "1", path);
    }
    fixture.write("changed", "2");
    fixture.write("staged", "2");
    fixture.git(["add", "staged"]);
    fixture.write("new", "");
    fixture.write("hidden", "");
    fixture.write("nobody/knows", "");
    let Some(_locked) = Locked::new(&fixture, &["private", "closed", "hidden", "nobody"]) else {
        return;
    };
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let status = repository.status(&Cancel::default());
    let status = status.expect("read the status");
    let output = fixture.try_git_in(
        fixture.path(),
        [
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--no-renames",
        ],
    );
    let output = String::from_utf8(output.stdout).expect("a text");
    let mut expected: Vec<_> = output.lines().map(str::to_owned).collect();
    expected.sort();
    assert_eq!(porcelain(&status), expected);
    assert!(expected.contains(&" M private".to_owned()), "{expected:?}");
    let closed: Vec<_> = status
        .closed_directories
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(closed, ["closed"]);
}

#[test]
fn a_working_directory_that_may_not_be_entered_is_a_failure() {
    let fixture = Fixture::new();
    fixture.commit_file("work/file", "1", "Begin");
    let git_dir = fixture.join(".git");
    let configured = ["config", "core.worktree", "../work"];
    fixture.git(configured);
    let Some(_locked) = Locked::new(&fixture, &["work"]) else {
        return;
    };
    let repository = Repository::open(&git_dir).expect("open the repository");
    assert!(repository.status(&Cancel::default()).is_err());
}
