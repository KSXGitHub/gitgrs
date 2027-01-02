use crate::{ChangeKind, FileChange, FileMode, GitError, Repository, Source, Status};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

fn status(fixture: &Fixture) -> Status {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    repository
        .status(&Cancel::default())
        .expect("read the status")
}

fn summary(changes: &[FileChange]) -> Vec<(ChangeKind, String)> {
    let path = |change: &FileChange| change.path().expect("it has one").to_string();
    changes
        .iter()
        .map(|change| (change.kind(), path(change)))
        .collect()
}

fn paths(changes: &[FileChange]) -> Vec<String> {
    summary(changes).into_iter().map(|(_, path)| path).collect()
}

#[test]
fn a_path_can_be_staged_and_unstaged_at_once() {
    use ChangeKind::{Deleted, Modified};
    let fixture = Fixture::new();
    for path in ["a", "b", "c"] {
        fixture.commit_file(path, "1", path);
    }
    fixture.write("a", "22");
    fixture.write("b", "22");
    fixture.git(["add", "b"]);
    fixture.write("b", "333");
    fs::remove_file(fixture.join("c")).expect("remove the file");
    let status = status(&fixture);
    assert_eq!(summary(&status.staged), [(Modified, "b".to_owned())]);
    let expected = [(Modified, "a"), (Modified, "b"), (Deleted, "c")];
    let expected = expected.map(|(kind, path)| (kind, path.to_owned()));
    assert_eq!(summary(&status.unstaged), expected);
    assert!(status.has_staged());
}

#[test]
fn a_clean_repository_has_an_empty_status() {
    let fixture = Fixture::new();
    fixture.commit_file("a", "1", "first");
    let status = status(&fixture);
    assert_eq!(status, Status::default());
    assert!(!status.has_staged());
}

/// A rename is shown as the two steps that can be staged on their own.
#[test]
fn what_is_staged_is_compared_with_the_last_commit() {
    use ChangeKind::{Added, Deleted};
    let fixture = Fixture::new();
    fixture.write("new", "1");
    fixture.git(["add", "new"]);
    assert_eq!(
        summary(&status(&fixture).staged),
        [(Added, "new".to_owned())],
    );
    fixture.commit("first");
    fixture.git(["mv", "new", "moved"]);
    let expected = [(Added, "moved".to_owned()), (Deleted, "new".to_owned())];
    assert_eq!(summary(&status(&fixture).staged), expected);
}

#[test]
fn untracked_files_are_listed_one_by_one() {
    let fixture = Fixture::new();
    fixture.commit_file(".gitignore", "ignored\n", "first");
    fixture.write("ignored", "1");
    fixture.write("dir/b", "1");
    fixture.write("dir/a", "1");
    symlink("dir", fixture.join("link")).expect("make a link");
    fixture.git(["init", "--quiet", "nested"]);
    let status = status(&fixture);
    assert_eq!(paths(&status.untracked), ["dir/a", "dir/b", "link"]);
    let link = status.untracked[2].new.as_ref().expect("it is there");
    assert_eq!(
        (link.mode, link.source),
        (FileMode::Symlink, Source::WorkDir),
    );
    assert_eq!(status.nested_repositories, ["nested".into()]);
    assert!(status.staged.is_empty() && status.unstaged.is_empty());
}

#[test]
fn a_file_that_is_to_be_added_is_untracked() {
    let fixture = Fixture::new();
    fixture.write("later", "1");
    fixture.git(["add", "--intent-to-add", "later"]);
    let status = status(&fixture);
    assert_eq!(paths(&status.untracked), ["later"]);
    assert_eq!((status.staged, status.unstaged), (vec![], vec![]));
}

#[test]
fn a_change_of_mode_or_type_shows_in_the_mode() {
    let fixture = Fixture::new();
    fixture.write("link", "1");
    fixture.write("script", "1");
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fixture.git(["update-index", "--chmod=+x", "script"]);
    fs::remove_file(fixture.join("link")).expect("remove the file");
    symlink("script", fixture.join("link")).expect("make a link");
    let status = status(&fixture);
    let modes = |change: &FileChange| change.mode_change().expect("the mode changed");
    assert_eq!(
        modes(&status.staged[0]),
        (FileMode::Regular, FileMode::Executable),
    );
    assert_eq!(
        modes(&status.unstaged[0]),
        (FileMode::Regular, FileMode::Symlink),
    );
    assert_eq!(
        modes(&status.unstaged[1]),
        (FileMode::Executable, FileMode::Regular),
    );
}

#[test]
fn a_conflict_has_up_to_three_versions() {
    let fixture = Fixture::new();
    fixture.commit_file("both", "0", "base");
    fixture.commit_file("gone", "0", "base 2");
    fixture.git(["switch", "--quiet", "--create", "theirs"]);
    fixture.commit_file("both", "1", "theirs 1");
    fixture.commit_file("gone", "1", "theirs 2");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("both", "2", "ours");
    fixture.git(["rm", "--quiet", "gone"]);
    fixture.commit("ours 2");
    let merge = fixture.try_git_in(fixture.path(), ["merge", "theirs"]);
    assert!(!merge.status.success(), "they conflict");
    let status = status(&fixture);
    let [both, gone] = status.conflicts.as_slice() else {
        panic!("two conflicts, not {:?}", status.conflicts);
    };
    assert_eq!(
        (both.path.clone(), gone.path.clone()),
        ("both".into(), "gone".into()),
    );
    let blob = |version: &Option<crate::FileVersion>| match version.as_ref()?.source {
        Source::Blob(blob) => Some(blob.to_string()),
        Source::Commit(_) | Source::WorkDir => None,
    };
    let stage = |name: &str| Some(fixture.git(["rev-parse", name]));
    assert_eq!(blob(&both.base), stage(":1:both"));
    assert_eq!(blob(&both.ours), stage(":2:both"));
    assert_eq!(blob(&both.theirs), stage(":3:both"));
    assert_eq!(
        (blob(&gone.ours), blob(&gone.theirs)),
        (None, stage(":3:gone")),
    );
    assert!(!status.has_staged());
}

fn commit_module(fixture: &Fixture, message: &str) {
    let person = ["-c", "user.name=A", "-c", "user.email=a@example.com"];
    let commit = ["commit", "--quiet", "--all", "--message", message];
    fixture.git_in(
        &fixture.join("module"),
        [person.as_slice(), &commit].concat(),
    );
}

fn with_submodule() -> Fixture {
    let fixture = Fixture::new();
    fixture.git(["init", "--quiet", "module"]);
    fixture.write("module/file", "1");
    fixture.git_in(&fixture.join("module"), ["add", "file"]);
    commit_module(&fixture, "1");
    fixture.git(["submodule", "--quiet", "add", "./module", "module"]);
    fixture.commit("first");
    fixture
}

#[test]
fn a_submodule_is_at_another_commit_or_dirty() {
    let fixture = with_submodule();
    assert_eq!(status(&fixture), Status::default());
    fixture.write("module/file", "2");
    let dirty = status(&fixture);
    assert_eq!(dirty.dirty_submodules, ["module".into()]);
    assert_eq!(dirty.unstaged, []);
    commit_module(&fixture, "2");
    let moved = status(&fixture);
    assert!(moved.dirty_submodules.is_empty());
    let head = fixture.git_in(&fixture.join("module"), ["rev-parse", "HEAD"]);
    let new = moved.unstaged[0].new.as_ref().expect("it is there");
    let Source::Commit(commit) = new.source else {
        panic!("a submodule is at a commit, not {:?}", new.source);
    };
    assert_eq!(commit.to_string(), head);
}

#[test]
fn a_hidden_submodule_is_not_reported() {
    let fixture = with_submodule();
    fixture.write("module/file", "2");
    fixture.write("module/new", "2");
    commit_module(&fixture, "2");
    fixture.write("module/file", "3");
    let shown = status(&fixture);
    assert_eq!((shown.unstaged.len(), shown.dirty_submodules.len()), (1, 1));
    fixture.git(["config", "submodule.module.gitgignore", "true"]);
    assert_eq!(status(&fixture), Status::default());
}

#[test]
fn a_bare_repository_has_no_status() {
    let fixture = Fixture::empty_directory();
    fixture.git(["init", "--quiet", "--bare", "."]);
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let result = repository.status(&Cancel::default());
    assert!(matches!(result, Err(GitError::Bare)));
}

#[test]
fn a_cancelled_scan_says_so() {
    let fixture = Fixture::new();
    fixture.write("a", "1");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let cancel = Cancel::default();
    cancel.cancel();
    assert!(matches!(
        repository.status(&cancel),
        Err(GitError::Cancelled)
    ));
}

/// Its content is the path that it points at, and not what is there.
#[test]
fn a_link_that_is_to_be_added_is_a_link() {
    let fixture = Fixture::new();
    symlink("secret", fixture.join("link")).expect("make a link");
    fixture.git(["add", "--intent-to-add", "link"]);
    let status = status(&fixture);
    let link = status.untracked[0].new.as_ref().expect("the link");
    assert_eq!(link.mode, FileMode::Symlink);
}

/// The library reads an executable file that has the size of the one in the index.
#[test]
fn a_pipe_in_the_place_of_a_program_is_a_change() {
    let fixture = Fixture::new();
    fixture.write("program", "");
    let permissions = || fs::Permissions::from_mode(0o755);
    fs::set_permissions(fixture.join("program"), permissions()).expect("make it executable");
    fixture.commit("first");
    fs::remove_file(fixture.join("program")).expect("remove the file");
    fixture.make_pipe("program");
    fs::set_permissions(fixture.join("program"), permissions()).expect("make it executable");
    assert_eq!(paths(&status(&fixture).unstaged), ["program"]);
}
