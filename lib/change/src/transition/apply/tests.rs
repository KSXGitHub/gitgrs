//! Operations that fail after some files are done.

use crate::{
    ChangeError, CheckoutTarget, ResetMode, Unrestored, checkout, discard, reset,
    testing::{new_fixture, open, paths, revision, state},
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    fs::{self, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
};

/// Make it impossible to write `z`, which comes after every other file, as `branch`
/// has it. No other file may have the same content.
fn lose_last_file(fixture: &Fixture, branch: &str) {
    let id = fixture.git(["rev-parse", &format!("{branch}:z")]);
    let (directory, file) = id.split_at_checked(2).unwrap();
    fs::remove_file(fixture.join(".git/objects").join(directory).join(file)).unwrap();
}

fn hard_reset(fixture: &Fixture, to: &str) -> Result<(), ChangeError> {
    let commit = revision(fixture, to);
    reset(&open(fixture), commit, ResetMode::Hard, &Cancel::default())
}

fn assert_taken_back(fixture: &Fixture, operation: impl Fn(&Fixture) -> Result<(), ChangeError>) {
    let before = state(fixture, fixture.path());
    let outcome = operation(fixture);
    assert!(
        matches!(outcome, Err(ChangeError::Git(_) | ChangeError::File { .. })),
        "{outcome:?}",
    );
    assert_eq!(state(fixture, fixture.path()), before);
}

/// Every tracked file but `plain` was changed by the user, and `other` has another
/// version of each, or none, or a file where its directory is. The user ignores what is
/// in `log`, and `other` has a file of that name.
fn edited() -> Fixture {
    let fixture = new_fixture();
    fixture.write(".gitignore", "log\n");
    for name in [
        "dir/edited",
        "edited",
        "gone/edited",
        "linked",
        "plain",
        "program",
        "z",
    ] {
        fixture.write(name, "1");
    }
    fixture.commit("first");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    fixture.git(["rm", "--quiet", "-r", "dir", "gone"]);
    for name in ["dir", "edited", "linked", "log", "plain", "program"] {
        fixture.write(name, "2");
    }
    fixture.write("z", "3");
    fixture.git(["add", "--force", "log"]);
    fixture.commit("second");
    fixture.git(["switch", "--quiet", "main"]);
    for name in ["dir/edited", "edited", "gone/edited", "program"] {
        fixture.write(name, "by the user");
    }
    fs::set_permissions(fixture.join("program"), Permissions::from_mode(0o755)).unwrap();
    fs::remove_file(fixture.join("linked")).unwrap();
    symlink("plain", fixture.join("linked")).unwrap();
    fixture.write("log/today", "ignored");
    fixture
}

#[test]
fn a_hard_reset_that_fails_loses_no_file_that_only_the_user_has() {
    let fixture = edited();
    lose_last_file(&fixture, "other");
    assert_taken_back(&fixture, |fixture| hard_reset(fixture, "other"));
}

/// A program that the user configured deletes the lock of the index.
#[test]
fn a_hard_reset_whose_index_cannot_be_written_loses_nothing() {
    let fixture = edited();
    fixture.write(".git/info/attributes", "z filter=meddle\n");
    let lock = fixture.join(".git/index.lock");
    let program = format!("rm '{}'; cat", lock.display());
    fixture.git(["config", "filter.meddle.smudge", &program]);
    assert_taken_back(&fixture, |fixture| hard_reset(fixture, "other"));
}

#[test]
fn a_discard_that_fails_brings_local_changes_back() {
    let fixture = new_fixture();
    fixture.write("a", "1");
    fixture.write("z", "2");
    fixture.commit("first");
    fixture.write("a", "by the user");
    fixture.write("z", "by the user");
    lose_last_file(&fixture, "main");
    assert_taken_back(&fixture, |fixture| {
        discard(&open(fixture), &paths(&["a", "z"]), &Cancel::default())
    });
}

/// `file` becomes a submodule, `module` becomes a file, and `new` is a submodule.
#[test]
fn a_checkout_that_fails_takes_submodules_back() {
    let fixture = new_fixture();
    let add_submodule = |path: &str| {
        let submodule = format!("160000,{},{path}", "1".repeat(40));
        fixture.git(["update-index", "--add", "--cacheinfo", &submodule]);
    };
    fixture.write("file", "1");
    fixture.write("z", "1");
    fixture.git(["add", "--all"]);
    add_submodule("module");
    fixture.git(["commit", "--quiet", "--message=first"]);
    fixture.git(["switch", "--quiet", "--create", "other"]);
    fixture.git(["rm", "--quiet", "--cached", "file", "module"]);
    fixture.write("module", "2");
    fixture.write("z", "3");
    fixture.git(["add", "module", "z"]);
    add_submodule("file");
    add_submodule("new");
    fixture.git(["commit", "--quiet", "--message=second"]);
    for name in ["file", "module"] {
        fs::remove_file(fixture.join(name)).unwrap();
    }
    fixture.git(["switch", "--quiet", "main"]);
    assert!(fixture.join("module").is_dir());
    lose_last_file(&fixture, "other");
    assert_taken_back(&fixture, |fixture| {
        let target = CheckoutTarget::Commit(revision(fixture, "other"));
        checkout(&open(fixture), &target, &Cancel::default()).map(drop)
    });
}

/// A program that the user configured puts a file where a directory was, and fails.
#[test]
fn what_cannot_be_put_back_is_kept_and_named() {
    let fixture = edited();
    fixture.write(".git/info/attributes", "z filter=meddle\n");
    for (key, value) in [("smudge", "echo > gone; exit 1"), ("required", "true")] {
        fixture.git(["config", &format!("filter.meddle.{key}"), value]);
    }
    let Err(ChangeError::Unrestored { unrestored, .. }) = hard_reset(&fixture, "other") else {
        panic!("the failure is not reported");
    };
    let [
        Unrestored {
            path,
            kept_as: Some(kept_as),
            ..
        },
    ] = &unrestored[..]
    else {
        panic!("{unrestored:?}");
    };
    assert_eq!(path, &fixture.join("gone/edited"));
    assert_eq!(fs::read(kept_as).unwrap(), b"by the user");
    assert_eq!(fixture.read("edited"), b"by the user");
    assert_eq!(fixture.read("log/today"), b"ignored");
}
