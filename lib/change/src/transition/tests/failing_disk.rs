//! Operations on a disk that fails at any point, and what they leave to the user.

use crate::{
    ChangeError, CheckoutTarget, ResetMode, StashOutcome,
    checkout::checkout_on,
    discard::discard_on,
    fail_as_planned,
    reset::reset_on,
    stash::{restore::apply_stash_on, save::save_stash_on},
    testing::{Faults, branch, copy, new_fixture, open, paths, revision},
    worktree::FsEdit,
};
use attempt::{Attempt, Operation, Snapshot};
use gitgrs_fixture::Fixture;
use gitgrs_git::Stash;
use gitgrs_host::{FsRename, Host, IoCopy, delegate_to_host};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    fs::{self, File, Permissions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};

mod attempt;

/// In every file whose content is in no commit.
const PRECIOUS: &str = "by the user";

/// Add a submodule that is not checked out.
fn add_submodule(fixture: &Fixture, path: &str) {
    let entry = format!("160000,{},{path}", "1".repeat(40));
    fixture.git(["update-index", "--add", "--cacheinfo", &entry]);
    fs::create_dir_all(fixture.join(path)).unwrap();
}

/// Between `main`, which is checked out, and `other`, files, links and submodules come, go
/// and take the place of one another. The user ignores what is in `log`, where `other` has
/// a file.
fn branches() -> Fixture {
    let fixture = new_fixture();
    // Without these, git reads every file of a copy to see that it did not change.
    fixture.git(["config", "core.checkStat", "minimal"]);
    fixture.git(["config", "core.trustCTime", "false"]);
    fixture.write(".gitignore", "log\n");
    for name in [
        "changed",
        "dir/file",
        "gone/deep/file",
        "moved",
        "program",
        "same",
    ] {
        fixture.write(name, "1");
    }
    symlink("same", fixture.join("link")).unwrap();
    add_submodule(&fixture, "module");
    fixture.commit("first");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    let old = ["dir", "gone", "link", "module", "moved", "program"];
    fixture.git([&["rm", "--quiet", "-r"][..], &old].concat());
    for name in ["added/deep/file", "changed", "dir", "link", "log", "module"] {
        fixture.write(name, "2");
    }
    symlink("changed", fixture.join("program")).unwrap();
    add_submodule(&fixture, "moved");
    add_submodule(&fixture, "sub/module");
    fixture.git(["add", "--force", "log"]);
    fixture.commit("second");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.write("log/today", format!("{PRECIOUS}: ignored"));
    fixture.write("notes", format!("{PRECIOUS}: untracked"));
    fixture.write("same", format!("{PRECIOUS}: same"));
    fixture
}

/// As [`branches`], and the user edited what `other` changes.
fn edited() -> Fixture {
    let fixture = branches();
    for name in ["changed", "dir/file", "gone/deep/file", "program"] {
        fixture.write(name, format!("{PRECIOUS}: {name}"));
    }
    fs::set_permissions(fixture.join("program"), Permissions::from_mode(0o755)).unwrap();
    fs::remove_file(fixture.join("link")).unwrap();
    symlink(PRECIOUS, fixture.join("link")).unwrap();
    fixture
}

/// As [`edited`], but `gone` is missing, and the index has a new file and another edit.
fn staged() -> Fixture {
    let fixture = edited();
    for name in ["changed", "new/deep/file"] {
        fixture.write(name, "staged");
        fixture.git(["add", name]);
    }
    fixture.write("changed", format!("{PRECIOUS}: changed"));
    fs::remove_dir_all(fixture.join("gone")).unwrap();
    fixture
}

/// The changes of [`staged`] and the untracked file are in a stash, which is the newest.
fn stashed() -> Fixture {
    let fixture = staged();
    fixture.git(["stash", "push", "--quiet", "--include-untracked"]);
    fixture
}

/// As [`stashed`], and the stash cannot be joined with a new commit.
fn conflicting() -> Fixture {
    let fixture = stashed();
    fixture.commit_file("changed", "3", "third");
    fixture
}

fn switch<Sys: FsEdit>(fixture: &Fixture) -> Result<(), ChangeError> {
    let target = CheckoutTarget::Branch(branch("other"));
    checkout_on::<Sys>(&open(fixture), &target, &Cancel::default()).map(drop)
}

fn hard_reset<Sys: FsEdit>(fixture: &Fixture) -> Result<(), ChangeError> {
    let commit = revision(fixture, "other");
    reset_on::<Sys>(&open(fixture), commit, ResetMode::Hard, &Cancel::default())
}

fn mixed_reset<Sys: FsEdit>(fixture: &Fixture) -> Result<(), ChangeError> {
    let commit = revision(fixture, "other");
    reset_on::<Sys>(&open(fixture), commit, ResetMode::Mixed, &Cancel::default())
}

fn discard_tracked<Sys: FsEdit>(fixture: &Fixture) -> Result<(), ChangeError> {
    let paths = paths(&["changed", "dir/file", "gone/deep/file", "link", "program"]);
    discard_on::<Sys>(&open(fixture), &paths, &Cancel::default())
}

fn stash_changes<Sys: FsEdit>(fixture: &Fixture) -> Result<(), ChangeError> {
    save_stash_on::<Sys>(&open(fixture), None, &Cancel::default()).map(drop)
}

/// Apply the newest stash.
fn apply<Sys: FsEdit>(fixture: &Fixture) -> Result<StashOutcome, ChangeError> {
    let stash = Stash {
        index: 0,
        commit: revision(fixture, "stash"),
        message: String::new(),
    };
    apply_stash_on::<Sys>(&open(fixture), &stash, &Cancel::default())
}

#[test]
fn a_checkout_that_fails_is_undone() {
    static FAULTS: Faults = Faults::new();
    struct FailingDisk;
    fail_as_planned!(FailingDisk, FAULTS);
    Attempt {
        template: branches(),
        faults: &FAULTS,
        operation: switch::<FailingDisk>,
    }
    .assert_undone_or_accounted_for();
}

#[test]
fn a_hard_reset_that_fails_is_undone() {
    static FAULTS: Faults = Faults::new();
    struct FailingDisk;
    fail_as_planned!(FailingDisk, FAULTS);
    Attempt {
        template: edited(),
        faults: &FAULTS,
        operation: hard_reset::<FailingDisk>,
    }
    .assert_undone_or_accounted_for();
}

#[test]
fn a_mixed_reset_that_fails_is_undone() {
    static FAULTS: Faults = Faults::new();
    struct FailingDisk;
    fail_as_planned!(FailingDisk, FAULTS);
    Attempt {
        template: edited(),
        faults: &FAULTS,
        operation: mixed_reset::<FailingDisk>,
    }
    .assert_undone_or_accounted_for();
}

#[test]
fn a_discard_that_fails_is_undone() {
    static FAULTS: Faults = Faults::new();
    struct FailingDisk;
    fail_as_planned!(FailingDisk, FAULTS);
    Attempt {
        template: staged(),
        faults: &FAULTS,
        operation: discard_tracked::<FailingDisk>,
    }
    .assert_undone_or_accounted_for();
}

#[test]
fn a_new_stash_that_fails_is_undone() {
    static FAULTS: Faults = Faults::new();
    struct FailingDisk;
    fail_as_planned!(FailingDisk, FAULTS);
    Attempt {
        template: staged(),
        faults: &FAULTS,
        operation: stash_changes::<FailingDisk>,
    }
    .assert_undone_or_accounted_for();
}

#[test]
fn an_applied_stash_that_fails_is_undone() {
    static FAULTS: Faults = Faults::new();
    struct FailingDisk;
    fail_as_planned!(FailingDisk, FAULTS);
    Attempt {
        template: stashed(),
        faults: &FAULTS,
        operation: |fixture| apply::<FailingDisk>(fixture).map(drop),
    }
    .assert_undone_or_accounted_for();
}

#[test]
fn a_stash_with_conflicts_that_fails_is_undone() {
    static FAULTS: Faults = Faults::new();
    struct FailingDisk;
    fail_as_planned!(FailingDisk, FAULTS);
    let template = conflicting();
    let fixture = Fixture::empty_directory();
    copy(&template, &fixture);
    let outcome = apply::<Host>(&fixture).unwrap();
    assert!(matches!(outcome, StashOutcome::Conflicts(_)), "{outcome:?}");
    Attempt {
        template,
        faults: &FAULTS,
        operation: |fixture| apply::<FailingDisk>(fixture).map(drop),
    }
    .assert_undone_or_accounted_for();
}

/// Say when the index was written. Only an index that is younger than the files proves
/// that they hold what it names.
fn set_index_time(fixture: &Fixture, time: SystemTime) {
    let index = File::options()
        .write(true)
        .open(fixture.join(".git/index"))
        .unwrap();
    index.set_modified(time).unwrap();
}

/// Files that only the user has are put back without writing them anew. A file whose content
/// the index has is not, but the error names it.
#[test]
fn a_full_disk_does_not_keep_local_changes_from_coming_back() {
    struct FullDisk;
    delegate_to_host!(
        FullDisk: FsCreateDir, FsOpen, FsRemoveDir, FsRemoveFile, FsRename, FsSymlink,
    );
    impl IoCopy for FullDisk {
        fn copy(_: &mut dyn Read, _: &mut dyn Write) -> io::Result<u64> {
            Err(ErrorKind::StorageFull.into())
        }
    }
    let template = staged();
    let before = Snapshot::of(&template);
    let operations: [Operation; 3] = [
        hard_reset::<FullDisk>,
        discard_tracked::<FullDisk>,
        stash_changes::<FullDisk>,
    ];
    let past = SystemTime::UNIX_EPOCH;
    let future = SystemTime::now()
        .checked_add(Duration::from_secs(60))
        .unwrap();
    for operation in operations {
        for (time, is_proof) in [(past, false), (future, true)] {
            let fixture = Fixture::empty_directory();
            copy(&template, &fixture);
            set_index_time(&fixture, time);
            let error = operation(&fixture).unwrap_err();
            before.assert_accounts_for(&fixture, &error);
            if !is_proof {
                assert_eq!(Snapshot::of(&fixture), before);
            }
        }
    }
}

/// The stash may then be the only place that has all of the changes.
#[test]
fn a_stash_is_kept_if_the_files_cannot_be_put_back() {
    static IS_BROKEN: AtomicBool = AtomicBool::new(false);
    struct DyingDisk;
    delegate_to_host!(
        DyingDisk: FsCreateDir, FsOpen, FsRemoveDir, FsRemoveFile, FsSymlink,
    );
    impl FsRename for DyingDisk {
        fn rename(from: &Path, to: &Path) -> io::Result<()> {
            if IS_BROKEN.load(Ordering::Relaxed) {
                return Err(ErrorKind::ReadOnlyFilesystem.into());
            }
            Host::rename(from, to)
        }
    }
    impl IoCopy for DyingDisk {
        fn copy(_: &mut dyn Read, _: &mut dyn Write) -> io::Result<u64> {
            IS_BROKEN.store(true, Ordering::Relaxed);
            Err(ErrorKind::StorageFull.into())
        }
    }
    let fixture = staged();
    let before = Snapshot::of(&fixture);
    let error = stash_changes::<DyingDisk>(&fixture).unwrap_err();
    assert!(
        matches!(&error, ChangeError::StashKept { cause } if matches!(**cause, ChangeError::Unrestored { .. })),
        "{error}",
    );
    before.assert_accounts_for(&fixture, &error);
    let message = error.to_string();
    assert!(
        message.ends_with("; the stash was kept, and has all of the changes"),
        "{message}",
    );
    fixture.git(["reset", "--quiet", "--hard"]);
    fixture.git(["stash", "pop", "--quiet", "--index"]);
    for name in ["changed", "dir/file", "program", "same"] {
        let content = format!("{PRECIOUS}: {name}");
        assert_eq!(fixture.read(name), content.as_bytes(), "{name}");
    }
    assert_eq!(fixture.read("new/deep/file"), b"staged");
}
