use super::{looks_like_repository, scan_for_repositories};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, os::unix::fs::symlink, path::PathBuf};

/// Directories with repositories in some of them.
fn projects() -> Fixture {
    let fixture = Fixture::empty_directory();
    for directory in ["b/plain", "b/work", "b/work/nested", "a", ".hidden/work"] {
        fs::create_dir_all(fixture.join(directory)).unwrap();
    }
    for arguments in [
        &["init", "--quiet", "b/work"][..],
        &["init", "--quiet", "b/work/nested"],
        &["init", "--quiet", "--bare", "a/bare.git"],
        &["init", "--quiet", ".hidden/work"],
    ] {
        fixture.git(arguments);
    }
    symlink(fixture.join("b"), fixture.join("link")).unwrap();
    fixture
}

fn scan(fixture: &Fixture, cancel: &Cancel, limit: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    scan_for_repositories(fixture.path().to_owned(), cancel, |path| {
        found.push(path.strip_prefix(fixture.path()).unwrap().to_owned());
        if found.len() == limit {
            cancel.cancel();
        }
    });
    found
}

#[test]
fn a_scan_finds_outer_repositories_alone() {
    let found = scan(&projects(), &Cancel::default(), usize::MAX);
    assert_eq!(found, ["a/bare.git", "b/work"].map(PathBuf::from));
}

#[test]
fn a_cancelled_scan_stops() {
    let found = scan(&projects(), &Cancel::default(), 1);
    assert_eq!(found, [PathBuf::from("a/bare.git")]);
}

#[test]
fn a_directory_with_repositories_is_none_itself() {
    let fixture = projects();
    let looks = |path| looks_like_repository(&fixture.join(path));
    assert!(looks("b/work") && looks("a/bare.git") && looks("b/work/.git"));
    assert!(!looks("b") && !looks("a") && !looks("missing"));
}
