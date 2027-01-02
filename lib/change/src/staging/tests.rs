use super::{record_submodule, stage, unstage};
use crate::{
    ChangeError, CommitRequest, commit,
    testing::{commit_id, copy, nest, new_fixture, open, paths, state},
};
use bstr::ByteSlice;
use gitgrs_fixture::Fixture;
use gitgrs_git::{RepoPath, Repository};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    ffi::OsStr,
    fs::{self, File, Permissions},
    os::unix::{
        ffi::OsStrExt,
        fs::{PermissionsExt, symlink},
        net::UnixListener,
    },
    thread,
    time::{Duration, SystemTime},
};

fn status(fixture: &Fixture) -> String {
    fixture.git(["status", "--porcelain=v2", "--untracked-files=all"])
}

fn short(fixture: &Fixture) -> Vec<String> {
    let status = fixture.git(["status", "--porcelain=v2", "--untracked-files=all"]);
    status
        .lines()
        .map(|line| {
            let mut fields = line.split(' ');
            let (kind, state) = (fields.next().unwrap(), fields.next().unwrap());
            let path = fields.next_back().unwrap_or(state);
            match kind {
                "?" => format!("?? {path}"),
                _ => format!("{state} {path}"),
            }
        })
        .collect()
}

fn run(
    operation: fn(&gitgrs_git::Repository, &[RepoPath], &Cancel) -> Result<(), ChangeError>,
    fixture: &Fixture,
    names: &[&str],
) -> Result<(), ChangeError> {
    operation(&open(fixture), &paths(names), &Cancel::default())
}

/// Check that the operation leaves what git does.
fn assert_like_git(
    fixture: &Fixture,
    operation: fn(&gitgrs_git::Repository, &[RepoPath], &Cancel) -> Result<(), ChangeError>,
    arguments: &[&str],
    names: &[&str],
) {
    let reference = Fixture::empty_directory();
    copy(fixture, &reference);
    let arguments: Vec<&str> = [arguments, &["--"], names].concat();
    reference.git(arguments);
    run(operation, fixture, names).unwrap();
    // Git compares the stat data before it refreshes the index, so this has to come
    // first.
    let stale = [&["diff-files", "--name-status", "--"], names].concat();
    assert_eq!(fixture.git(&stale), reference.git(&stale));
    let index = ["ls-files", "--stage"];
    assert_eq!(fixture.git(index), reference.git(index));
    assert_eq!(status(fixture), status(&reference));
}

/// `a` edited, `b` staged and edited again, `c` deleted.
fn edited() -> Fixture {
    let fixture = new_fixture();
    for name in ["a", "b", "c"] {
        fixture.write(name, "1");
    }
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fixture.write("a", "2");
    fixture.write("b", "2");
    fixture.git(["add", "b"]);
    fixture.write("b", "3");
    fs::remove_file(fixture.join("c")).unwrap();
    assert_eq!(short(&fixture), [".M a", "MM b", ".D c"]);
    fixture
}

#[test]
fn staging_changes_the_named_file_alone() {
    let fixture = edited();
    run(stage, &fixture, &["a"]).unwrap();
    assert_eq!(short(&fixture), ["M. a", "MM b", ".D c"]);
}

#[test]
fn unstaging_leaves_the_file_as_it_is() {
    let fixture = edited();
    run(unstage, &fixture, &["b"]).unwrap();
    assert_eq!(short(&fixture), [".M a", ".M b", ".D c"]);
    assert_eq!(fixture.read("b"), b"3");
}

#[test]
fn a_file_that_is_gone_is_staged_as_deleted() {
    let fixture = edited();
    run(stage, &fixture, &["c"]).unwrap();
    assert_eq!(short(&fixture), [".M a", "MM b", "D. c"]);
    run(unstage, &fixture, &["c"]).unwrap();
    assert_eq!(short(&fixture), [".M a", "MM b", ".D c"]);
}

/// Every kind of change that one file can have, at once.
fn changed_in_every_way() -> Fixture {
    let fixture = new_fixture();
    fixture.git(["config", "core.autocrlf", "input"]);
    for name in [
        "edit",
        "delete",
        "chmod",
        "chmod-back",
        "link",
        "to-link",
        "to-directory",
        "d/to-file",
        "d/e/f",
    ] {
        fixture.write(name, name);
    }
    fs::set_permissions(fixture.join("chmod-back"), Permissions::from_mode(0o755)).unwrap();
    symlink("edit", fixture.join("from-link")).unwrap();
    fixture.write("link", "");
    fs::remove_file(fixture.join("link")).unwrap();
    symlink("edit", fixture.join("link")).unwrap();
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fixture.write("edit", "one\r\ntwo\r\n");
    fs::remove_file(fixture.join("delete")).unwrap();
    fs::set_permissions(fixture.join("chmod"), Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(fixture.join("chmod-back"), Permissions::from_mode(0o644)).unwrap();
    fs::remove_file(fixture.join("from-link")).unwrap();
    fixture.write("from-link", "edit");
    for name in ["link", "to-link"] {
        fs::remove_file(fixture.join(name)).unwrap();
        symlink("no where", fixture.join(name)).unwrap();
    }
    fs::remove_file(fixture.join("to-directory")).unwrap();
    fixture.write("to-directory/new", "new");
    fs::remove_dir_all(fixture.join("d")).unwrap();
    fixture.write("d", "a file");
    fixture.write("added/new", "new");
    fixture
}

const EVERY: [&str; 13] = [
    "edit",
    "delete",
    "chmod",
    "chmod-back",
    "from-link",
    "link",
    "to-link",
    "to-directory",
    "to-directory/new",
    "d",
    "d/to-file",
    "d/e/f",
    "added/new",
];

#[test]
fn every_kind_of_change_is_staged_as_git_does_and_unstaged_again() {
    let fixture = changed_in_every_way();
    let before = status(&fixture);
    assert_like_git(&fixture, stage, &["add", "--all"], &EVERY);
    assert_eq!(fixture.git(["show", ":edit"]), "one\ntwo");
    assert_like_git(&fixture, unstage, &["reset", "--quiet"], &EVERY);
    assert_eq!(status(&fixture), before);
}

/// A file cannot be in the index next to one that treats it as a directory.
#[test]
fn a_file_replaces_the_directory_that_it_took_the_place_of() {
    let fixture = changed_in_every_way();
    assert_like_git(&fixture, stage, &["add", "--all"], &["d"]);
    assert_like_git(&fixture, stage, &["add", "--all"], &["to-directory/new"]);
    run(unstage, &fixture, &["to-directory", "d/e/f", "d/to-file"]).unwrap();
    assert_eq!(fixture.git(["diff", "--cached", "--name-only"]), "");
}

#[test]
fn a_path_need_not_be_text() {
    let fixture = new_fixture();
    fixture.commit("first");
    let name = b"na\xffme\n";
    fs::write(fixture.path().join(OsStr::from_bytes(name)), "1").unwrap();
    let path = [RepoPath::from(name.as_bstr())];
    stage(&open(&fixture), &path, &Cancel::default()).unwrap();
    assert_eq!(fixture.git(["ls-files"]), r#""na\377me\n""#);
}

#[test]
fn before_the_first_commit_unstaging_takes_everything_out() {
    let fixture = new_fixture();
    fixture.write("a", "1");
    run(stage, &fixture, &["a"]).unwrap();
    assert_eq!(fixture.git(["ls-files"]), "a");
    run(unstage, &fixture, &["a"]).unwrap();
    assert_eq!(fixture.git(["ls-files"]), "");
    assert_eq!(fixture.read("a"), b"1");
}

fn conflicted() -> Fixture {
    let fixture = new_fixture();
    fixture.write("deleted", "1");
    fixture.write("file", "1");
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    fixture.write("deleted", "2");
    fixture.write("file", "2");
    fixture.git(["commit", "--quiet", "--all", "--message=second"]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.git(["rm", "--quiet", "deleted"]);
    fixture.write("file", "3");
    fixture.git(["commit", "--quiet", "--all", "--message=third"]);
    fixture.try_git_in(fixture.path(), ["merge", "other"]);
    assert_eq!(short(&fixture), ["DU deleted", "UU file"]);
    fixture
}

#[test]
fn staging_settles_a_conflict() {
    let fixture = conflicted();
    fixture.write("file", "4");
    fs::remove_file(fixture.join("deleted")).unwrap();
    assert_like_git(&fixture, stage, &["add", "--all"], &["file", "deleted"]);
    assert_eq!(short(&fixture), ["M. file"]);
}

#[test]
fn unstaging_a_conflict_returns_to_the_current_commit() {
    let fixture = conflicted();
    assert_like_git(
        &fixture,
        unstage,
        &["reset", "--quiet"],
        &["file", "deleted"],
    );
}

#[test]
fn a_file_that_was_only_announced_is_staged_with_its_content() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.write("a", "1");
    fixture.git(["add", "--intent-to-add", "a"]);
    assert_like_git(&fixture, stage, &["add"], &["a"]);
    assert_eq!(fixture.git(["show", ":a"]), "1");
}

#[test]
fn a_submodule_is_staged_as_the_commit_it_is_at() {
    let fixture = new_fixture();
    fixture.commit("first");
    let inner = nest(&fixture, "sub");
    let refused = run(stage, &fixture, &["sub"]);
    assert!(matches!(refused, Err(ChangeError::Untrackable(path)) if path == "sub".into()));
    fixture.git_in(
        &inner,
        ["commit", "--quiet", "--allow-empty", "--message=one"],
    );
    assert_like_git(&fixture, stage, &["add"], &["sub"]);
    fixture.commit("second");
    fixture.git_in(
        &inner,
        ["commit", "--quiet", "--allow-empty", "--message=two"],
    );
    assert_like_git(&fixture, stage, &["add"], &["sub"]);
    assert_eq!(short(&fixture), ["M. sub"]);
    assert_like_git(&fixture, unstage, &["reset", "--quiet"], &["sub"]);
    fs::remove_dir_all(&inner).unwrap();
    fs::create_dir(&inner).unwrap();
    run(stage, &fixture, &["sub"]).unwrap();
    assert_eq!(short(&fixture), [""; 0]);
}

#[test]
fn a_submodule_is_recorded_at_another_commit_than_it_has_checked_out() {
    let fixture = new_fixture();
    let inner = nest(&fixture, "sub");
    for message in ["--message=one", "--message=two"] {
        fixture.git_in(&inner, ["commit", "--quiet", "--allow-empty", message]);
    }
    let first = fixture.git_in(&inner, ["rev-parse", "HEAD~1"]);
    fixture.commit("first");
    record_submodule(&open(&fixture), &"sub".into(), commit_id(&first)).unwrap();
    assert_eq!(fixture.git(["rev-parse", ":sub"]), first);
    assert_eq!(short(&fixture), ["MM sub"]);
}

#[test]
fn what_git_cannot_hold_is_refused_and_nothing_else_is_staged() {
    let fixture = edited();
    fs::create_dir(fixture.join("empty")).unwrap();
    let _socket = UnixListener::bind(fixture.join("socket")).unwrap();
    for name in ["empty", "socket"] {
        let refused = run(stage, &fixture, &["a", name]);
        assert!(matches!(refused, Err(ChangeError::Untrackable(path)) if path == name.into()));
    }
    for name in [".git/config", "x/../../y"] {
        let refused = run(stage, &fixture, &["a", name]);
        assert!(matches!(refused, Err(ChangeError::ForbiddenPath(path)) if path == name.into()));
    }
    assert_eq!(short(&fixture), [".M a", "MM b", ".D c"]);
}

/// The executable bit means nothing where `core.fileMode` is off, and a link is a
/// file with its destination where `core.symlinks` is.
#[test]
fn a_poor_file_system_changes_no_mode() {
    let fixture = new_fixture();
    fixture.write("tool", "1");
    fixture.write("target", "1");
    symlink("target", fixture.join("link")).unwrap();
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fixture.git(["config", "core.fileMode", "false"]);
    fixture.git(["config", "core.symlinks", "false"]);
    fixture.git(["update-index", "--chmod=+x", "tool"]);
    fixture.write("tool", "2");
    fs::remove_file(fixture.join("link")).unwrap();
    fixture.write("link", "tool");
    fixture.write("new", "1");
    fs::set_permissions(fixture.join("new"), Permissions::from_mode(0o755)).unwrap();
    assert_like_git(&fixture, stage, &["add"], &["tool", "link", "new"]);
    assert_eq!(
        fixture.git(["ls-files", "--format=%(objectmode) %(path)"]),
        "120000 link\n100644 new\n100644 target\n100755 tool",
    );
}

#[test]
fn a_file_outside_of_the_sparse_checkout_is_not_deleted_by_staging() {
    let fixture = new_fixture();
    fixture.write("in/a", "1");
    fixture.write("out/b", "1");
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fixture.git(["sparse-checkout", "set", "in"]);
    run(stage, &fixture, &["out/b"]).unwrap();
    assert_eq!(short(&fixture), [""; 0]);
    fixture.git(["rm", "--quiet", "--cached", "--sparse", "out/b"]);
    run(unstage, &fixture, &["out/b"]).unwrap();
    assert_eq!(short(&fixture), [""; 0]);
    assert!(fixture.git(["ls-files", "-t"]).contains("S out/b"));
}

#[test]
fn a_file_that_is_there_stays_there_outside_of_the_sparse_checkout() {
    let fixture = new_fixture();
    fixture.write("in/a", "1");
    fixture.commit_file("out/b", "1", "first");
    fixture.git(["sparse-checkout", "set", "in"]);
    fixture.git(["update-index", "--no-skip-worktree", "out/b"]);
    // Otherwise git mends the mark of a file that is there before it prints it.
    fixture.git(["config", "sparse.expectFilesOutsideOfPatterns", "true"]);
    fixture.write("out/b", "2");
    run(stage, &fixture, &["out/b"]).unwrap();
    run(unstage, &fixture, &["out/b"]).unwrap();
    assert_eq!(fixture.git(["ls-files", "-t", "out/b"]), "H out/b");
    assert_eq!(short(&fixture), [".M out/b"]);
}

/// The files below it are left for the user to stage.
#[test]
fn a_directory_in_the_place_of_a_file_is_staged_as_its_deletion() {
    let fixture = changed_in_every_way();
    run(stage, &fixture, &["to-directory"]).unwrap();
    let staged = ["diff", "--cached", "--name-status"];
    assert_eq!(fixture.git(staged), "D\tto-directory");
}

#[test]
fn a_locked_index_is_named() {
    let fixture = edited();
    fixture.write(".git/index.lock", "");
    let outcome = run(stage, &fixture, &["a"]);
    assert!(
        matches!(outcome, Err(ChangeError::IndexLocked(path)) if path.ends_with(".git/index.lock")),
    );
    fs::remove_file(fixture.join(".git/index.lock")).unwrap();
    run(stage, &fixture, &["a"]).unwrap();
    assert!(!fixture.join(".git/index.lock").exists());
}

/// Editors and prompts run `git status` all the time.
#[test]
fn an_index_that_is_locked_for_a_moment_is_waited_for() {
    let fixture = edited();
    let lock = fixture.join(".git/index.lock");
    File::create_new(&lock).unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(150));
            fs::remove_file(lock).unwrap();
        });
        run(stage, &fixture, &["a"]).unwrap();
    });
}

#[test]
fn a_cancelled_operation_stages_nothing() {
    let fixture = edited();
    let cancel = Cancel::default();
    cancel.cancel();
    for operation in [stage, unstage] {
        let outcome = operation(&open(&fixture), &paths(&["a", "b"]), &cancel);
        assert!(matches!(outcome, Err(ChangeError::Cancelled)));
    }
    assert_eq!(short(&fixture), [".M a", "MM b", ".D c"]);
}

/// Nothing but its content tells that `file` has changed since the index was written.
#[test]
fn a_change_in_the_instant_of_the_old_index_is_not_hidden_by_the_new_one() {
    let fixture = new_fixture();
    fixture.git(["config", "core.trustCTime", "false"]);
    fixture.write("file", "1");
    fixture.write("same", "1");
    let instant = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let set_time = |name: &str| {
        let file = File::options().write(true).open(fixture.join(name));
        file.unwrap().set_modified(instant).unwrap();
    };
    for name in ["file", "same"] {
        set_time(name);
    }
    fixture.commit("first");
    fixture.write("file", "2");
    set_time("file");
    set_time(".git/index");
    fixture.write("new", "1");
    run(stage, &fixture, &["new"]).unwrap();
    assert_eq!(fixture.git(["diff-files", "--name-only"]), "file");
    assert_eq!(short(&fixture), [".M file", "A. new"]);
}

/// As `GIT_DIR` and `GIT_WORK_TREE` do it. The files lie in another repository, which has to
/// stay as it is.
#[test]
fn files_elsewhere_are_staged_and_committed_in_the_repository_that_was_opened() {
    let bare = new_fixture();
    bare.git(["config", "core.bare", "true"]);
    let outer = new_fixture();
    outer.commit_file("files/a", "1", "outer");
    let before = state(&outer, outer.path());
    let repository = Repository::open(&bare.join(".git")).unwrap();
    let repository = repository.with_work_dir(&outer.join("files")).unwrap();
    let cancel = Cancel::default();
    stage(&repository, &paths(&["a"]), &cancel).unwrap();
    let request = CommitRequest {
        message: "inner".to_owned(),
        ..CommitRequest::default()
    };
    commit(&repository, &request, &cancel).unwrap();
    assert_eq!(bare.git(["log", "--format=%s"]), "inner");
    assert_eq!(bare.git(["ls-tree", "--name-only", "HEAD"]), "a");
    assert_eq!(state(&outer, outer.path()), before);
}

/// Opening it would wait for a program that writes to it.
#[test]
fn a_pipe_cannot_be_staged() {
    let fixture = new_fixture();
    fixture.commit_file("file", "1", "first");
    fs::remove_file(fixture.join("file")).unwrap();
    fixture.make_pipe("file");
    let result = stage(&open(&fixture), &paths(&["file"]), &Cancel::default());
    assert!(
        matches!(result, Err(ChangeError::Untrackable(_))),
        "{result:?}",
    );
}
