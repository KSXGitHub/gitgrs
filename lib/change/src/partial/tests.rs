use super::{
    content_id, to_index_content, to_worktree_content, write_index_content, write_index_content_on,
    write_worktree_content, write_worktree_content_on,
};
use crate::{
    ChangeError, fail_as_planned,
    testing::{Broken, Faults, new_fixture, open, state},
};
use bstr::ByteSlice;
use gitgrs_fixture::Fixture;
use gitgrs_git::{BlobId, FileMode, RepoPath};
use pretty_assertions::assert_eq;
use std::{
    fs::{self, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
};

fn blob(fixture: &Fixture, bytes: &[u8]) -> BlobId {
    content_id(&open(fixture), bytes).unwrap()
}

fn status(fixture: &Fixture) -> String {
    fixture.git(["status", "--short"])
}

fn committed(content: &str) -> Fixture {
    let fixture = new_fixture();
    fixture.commit_file("file", content, "first");
    fixture
}

fn path() -> RepoPath {
    "file".into()
}

#[test]
fn some_lines_of_a_file_are_staged() {
    let fixture = committed("one\ntwo\n");
    fixture.write("file", "1\n2\n");
    let old = blob(&fixture, b"one\ntwo\n");
    let id = write_index_content(
        &open(&fixture),
        &path(),
        Some(old),
        b"1\ntwo\n",
        FileMode::Regular,
    );
    assert_eq!(id.unwrap(), blob(&fixture, b"1\ntwo\n"));
    assert_eq!(fixture.git(["show", ":file"]), "1\ntwo");
    assert_eq!(status(&fixture), "MM file");
}

#[test]
fn staging_all_lines_leaves_the_file_clean() {
    let fixture = committed("one\n");
    fixture.write("file", "1\n");
    let old = blob(&fixture, b"one\n");
    write_index_content(
        &open(&fixture),
        &path(),
        Some(old),
        b"1\n",
        FileMode::Regular,
    )
    .unwrap();
    // This compares the stat data alone, which `git status` would bring up to date.
    assert_eq!(fixture.git(["diff-files"]), "");
    assert_eq!(status(&fixture), "M  file");
}

#[test]
fn a_part_of_a_new_file_is_staged_with_its_mode() {
    let fixture = new_fixture();
    fixture.write("d/tool", "1\n2\n");
    let tool = "d/tool".into();
    for mode in [FileMode::Regular, FileMode::Executable] {
        let current = (mode == FileMode::Executable).then(|| blob(&fixture, b"1\n"));
        write_index_content(&open(&fixture), &tool, current, b"1\n", mode).unwrap();
        let entry = fixture.git(["ls-files", "--format=%(objectmode) %(path)"]);
        assert_eq!(entry, format!("{} d/tool", mode.octal()));
    }
    let announced = new_fixture();
    announced.write("file", "1\n2\n");
    announced.git(["add", "--intent-to-add", "file"]);
    write_index_content(&open(&announced), &path(), None, b"1\n", FileMode::Regular).unwrap();
    assert_eq!(status(&announced), "AM file");
}

#[test]
fn an_index_that_changed_meanwhile_is_not_overwritten() {
    let fixture = committed("one\n");
    let repository = open(&fixture);
    for expected in [None, Some(blob(&fixture, b"other"))] {
        let outcome = write_index_content(&repository, &path(), expected, b"x", FileMode::Regular);
        assert!(matches!(outcome, Err(ChangeError::ContentMoved(moved)) if moved == path()));
    }
    let gone = write_index_content(
        &repository,
        &"none".into(),
        Some(blob(&fixture, b"")),
        b"x",
        FileMode::Regular,
    );
    assert!(matches!(gone, Err(ChangeError::ContentMoved(_))));
    assert_eq!(status(&fixture), "");
}

#[test]
fn only_a_file_has_content_to_stage() {
    let fixture = committed("one\n");
    let outcome = write_index_content(&open(&fixture), &path(), None, b"", FileMode::Submodule);
    assert!(matches!(outcome, Err(ChangeError::Submodule(_))));
    let hidden = ".git/hooks/pre-commit".into();
    let outcome = write_index_content(&open(&fixture), &hidden, None, b"", FileMode::Regular);
    assert!(matches!(outcome, Err(ChangeError::ForbiddenPath(_))));
}

#[test]
fn no_file_takes_the_place_of_a_submodule() {
    let fixture = committed("one\n");
    let submodule = format!("160000,{},sub", fixture.git(["rev-parse", "HEAD"]));
    fixture.git(["update-index", "--add", "--cacheinfo", &submodule]);
    let outcome = write_worktree_content(&open(&fixture), &"sub".into(), None, b"x");
    assert!(matches!(outcome, Err(ChangeError::Submodule(path)) if path == "sub".into()));
    assert!(!fixture.join("sub").exists());
}

#[test]
fn some_lines_of_a_file_are_discarded_without_touching_its_mode() {
    let fixture = committed("one\n");
    fixture.write("file", "1\n2\n");
    fs::set_permissions(fixture.join("file"), Permissions::from_mode(0o755)).unwrap();
    let old = blob(&fixture, b"1\n2\n");
    write_worktree_content(&open(&fixture), &path(), Some(old), b"one\n2\n").unwrap();
    assert_eq!(fixture.read("file"), b"one\n2\n");
    let mode = fixture
        .join("file")
        .metadata()
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
}

#[test]
fn a_deleted_file_comes_back_in_part() {
    let fixture = committed("one\n");
    fixture.git(["update-index", "--chmod=+x", "file"]);
    fs::remove_file(fixture.join("file")).unwrap();
    write_worktree_content(&open(&fixture), &path(), None, b"o").unwrap();
    assert_eq!(fixture.read("file"), b"o");
    let mode = fixture
        .join("file")
        .metadata()
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111);
}

#[test]
fn the_destination_of_a_link_is_its_content() {
    let fixture = new_fixture();
    fixture.write("target", "1");
    symlink("target", fixture.join("file")).unwrap();
    let old = blob(&fixture, b"target");
    write_worktree_content(&open(&fixture), &path(), Some(old), b"other").unwrap();
    assert_eq!(
        fixture.join("file").read_link().unwrap().to_str(),
        Some("other"),
    );
    assert_eq!(fixture.read("target"), b"1");
}

#[test]
fn a_file_that_changed_meanwhile_is_not_overwritten() {
    let fixture = committed("one\n");
    let repository = open(&fixture);
    let other = Some(blob(&fixture, b"other"));
    fs::create_dir(fixture.join("directory")).unwrap();
    for (name, expected) in [
        ("file", None),
        ("file", other),
        ("none", other),
        ("directory", None),
        ("file/below", None),
    ] {
        let outcome = write_worktree_content(&repository, &name.into(), expected, b"x");
        assert!(matches!(outcome, Err(ChangeError::ContentMoved(moved)) if moved == name.into()));
    }
    assert_eq!(status(&fixture), "");
}

#[test]
fn content_goes_through_the_filters_both_ways() {
    let fixture = committed("one\n");
    let upper = "*.u filter=upper\n*.txt text eol=crlf\n*.w working-tree-encoding=UTF-16LE\n";
    fixture.write(".gitattributes", upper);
    fixture.git(["config", "filter.upper.clean", "tr a-z A-Z"]);
    fixture.git(["config", "filter.upper.smudge", "tr A-Z a-z"]);
    fixture.git(["add", "--all"]);
    for (name, worktree, index) in [
        ("a.u", b"ab\n".as_bstr(), b"AB\n".as_bstr()),
        ("a.txt", b"a\r\nb\r\n".into(), b"a\nb\n".into()),
        ("a.w", b"a\0\n\0".into(), b"a\n".into()),
        ("plain", b"a\r\nb\0".into(), b"a\r\nb\0".into()),
    ] {
        let path = name.into();
        let cleaned = to_index_content(&open(&fixture), &path, worktree).unwrap();
        assert_eq!(cleaned.as_bstr(), index, "{name}");
        let smudged = to_worktree_content(&open(&fixture), &path, index).unwrap();
        assert_eq!(smudged.as_bstr(), worktree, "{name}");
    }
}

#[test]
fn a_filter_that_fails_is_an_error_if_it_is_required() {
    let fixture = committed("one\n");
    fixture.write(".gitattributes", "file filter=broken\n");
    fixture.git(["config", "filter.broken.clean", "false"]);
    fixture.git(["config", "filter.broken.required", "true"]);
    assert!(to_index_content(&open(&fixture), &path(), b"one\n").is_err());
}

#[test]
fn an_index_that_cannot_be_written_stays() {
    static FAULTS: Faults = Faults::new();
    struct FullDisk;
    fail_as_planned!(FullDisk, FAULTS);
    FAULTS.plan(Broken::AllFrom(0));
    let fixture = committed("one\n");
    let before = state(&fixture, fixture.path());
    let old = Some(blob(&fixture, b"one\n"));
    let mode = FileMode::Regular;
    write_index_content_on::<FullDisk>(&open(&fixture), &path(), old, b"1\n", mode).unwrap_err();
    assert_eq!(state(&fixture, fixture.path()), before);
    assert!(!fixture.join(".git/index.lock").exists());
}

/// Every step fails once, for a file that is there and for one that is missing together
/// with its directories.
#[test]
fn a_file_that_cannot_be_written_stays() {
    static FAULTS: Faults = Faults::new();
    struct FailingDisk;
    fail_as_planned!(FailingDisk, FAULTS);
    let fixture = committed("one\n");
    for (path, old) in [
        ("file", Some(blob(&fixture, b"one\n"))),
        ("new/deep/file", None),
    ] {
        let path = path.into();
        let before = state(&fixture, fixture.path());
        let write = |step: usize| {
            FAULTS.plan(Broken::One(step));
            write_worktree_content_on::<FailingDisk>(&open(&fixture), &path, old, b"1\n")
        };
        let failures = (0..).take_while(|step| {
            let is_failure = write(*step).is_err();
            if is_failure {
                assert_eq!(state(&fixture, fixture.path()), before, "{path:?} {step}");
            }
            is_failure
        });
        assert!(failures.count() > 2);
        assert_eq!(fixture.read(path.as_path()), b"1\n");
    }
}
