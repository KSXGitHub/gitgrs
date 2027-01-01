use super::{Pending, relative_path};
use crate::{RemoteError, RemoteResult, RemoteUrl};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

#[test]
fn a_relative_path_goes_up_to_what_both_have_in_common() {
    let cases = [
        ("/a/b/c", "/a/b/.git/modules/c", "../.git/modules/c"),
        ("/a/b/.git/modules/c", "/a/b/c", "../../../c"),
        ("/a", "/a/b", "b"),
        ("/a/bc", "/a/bcd", "../bcd"),
    ];
    for (from, to, expected) in cases {
        let found = relative_path(Path::new(from), Path::new(to));
        assert_eq!(found, Path::new(expected), "{from} {to}");
    }
}

/// Where the submodule of a repository goes that has one at `path`, and a symbolic
/// link of the name `link`.
fn work_dir_of(path: &str) -> (Fixture, RemoteResult<Option<PathBuf>>) {
    let fixture = Fixture::new();
    let entry = format!("[submodule \"module\"]\npath = {path}\nurl = /nowhere\n");
    fixture.write(".gitmodules", entry);
    symlink("/", fixture.join("link")).expect("make a link");
    let repository = gitgrs_git::Repository::open(fixture.path()).expect("a repository");
    let parent = repository.local();
    let submodules = parent.submodules().expect("valid").expect("it has one");
    let pending = Pending {
        parent: &parent,
        parent_url: &RemoteUrl::parse("/somewhere").expect("a URL"),
        submodule: submodules.into_iter().next().expect("it has one"),
    };
    let work_dir = pending.work_dir();
    (fixture, work_dir)
}

#[test]
fn a_submodule_stays_within_the_working_directory() {
    let (fixture, work_dir) = work_dir_of("a/module");
    let expected = fixture.join("a/module");
    assert_eq!(work_dir.expect("an allowed path"), Some(expected));
    for path in ["link", "link/module", ".git/module", "a/.GIT"] {
        let (_, work_dir) = work_dir_of(path);
        assert!(
            matches!(&work_dir, Err(RemoteError::ForbiddenSubmodulePath { .. })),
            "{path}: {work_dir:?}",
        );
    }
    for path in ["../module", "/module"] {
        let (_, work_dir) = work_dir_of(path);
        assert!(work_dir.is_err(), "{path}: {work_dir:?}");
    }
}
