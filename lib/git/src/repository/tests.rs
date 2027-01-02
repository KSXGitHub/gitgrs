use crate::{GitError, Location, Repository};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, path::PathBuf};

fn location(path: PathBuf) -> Location {
    Repository::discover(&path)
        .expect("find the repository")
        .location()
}

#[test]
fn a_repository_is_found_from_anywhere_inside_it() {
    let fixture = Fixture::new();
    fixture.write("deep/er/file", "");
    let expected = Location {
        git_dir: fixture.join(".git"),
        common_dir: fixture.join(".git"),
        work_dir: Some(fixture.path().to_owned()),
    };
    for path in ["", "deep/er", ".git", ".git/refs"] {
        assert_eq!(location(fixture.join(path)), expected, "from {path:?}");
    }
}

#[test]
fn a_directory_outside_any_repository_is_an_error() {
    let fixture = Fixture::empty_directory();
    assert!(Repository::discover(fixture.path()).is_err());
}

#[test]
fn a_bare_repository_is_named_after_its_git_directory() {
    let fixture = Fixture::empty_directory();
    fixture.git(["init", "--quiet", "--bare", "project.git"]);
    let repository = Repository::open(&fixture.join("project.git")).expect("open the repository");
    assert_eq!(repository.location().name(), "project.git");
    assert_eq!(repository.location().work_dir, None);
    assert!(matches!(repository.work_dir(), Err(GitError::Bare)));
}

#[test]
fn a_linked_worktree_shares_the_common_directory() {
    let fixture = Fixture::new();
    fixture.commit("first");
    let linked = Fixture::empty_directory();
    let path = linked.join("linked");
    fixture.git(["worktree", "add", "--quiet", path.to_str().expect("ASCII")]);
    let expected = Location {
        git_dir: fixture.join(".git/worktrees/linked"),
        common_dir: fixture.join(".git"),
        work_dir: Some(path.clone()),
    };
    assert_eq!(location(path), expected);
}

#[test]
fn a_root_directory_is_its_own_name() {
    let root = PathBuf::from("/");
    let location = Location {
        git_dir: root.join(".git"),
        common_dir: root.join(".git"),
        work_dir: Some(root),
    };
    assert_eq!(location.name(), "/");
}

#[test]
fn a_new_repository_gets_its_missing_parents() {
    let fixture = Fixture::empty_directory();
    let path = fixture.join("a/b");
    let repository = Repository::init(&path).expect("create the repository");
    assert_eq!(repository.location().work_dir, Some(path.clone()));
    assert_eq!(
        fixture.git_in(&path, ["rev-parse", "--is-bare-repository"]),
        "false",
    );
}

#[test]
fn reopening_reads_the_configuration_again() {
    let fixture = Fixture::new();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    fixture.git(["config", "gitg.mainline", "refs/heads/main"]);
    fixture.git(["config", "gitg.filter.decorated", "yes"]);
    assert_eq!(repository.config_value("gitg.mainline"), None);
    let repository = repository.reopen().expect("open it again");
    assert_eq!(
        repository.config_value("gitg.mainline"),
        Some("refs/heads/main".into()),
    );
    assert_eq!(repository.config_flag("gitg.filter.decorated"), Some(true));
    assert_eq!(repository.config_flag("gitg.filter.absent"), None);
}

#[test]
fn a_local_value_is_not_one_of_another_file() {
    let fixture = Fixture::new();
    fixture.write("included", "[user]\n\tsigningKey = a\n");
    fixture.git(["config", "include.path", "../included"]);
    let repository = Repository::open(fixture.path()).unwrap();
    assert_eq!(
        repository.local_config_value("user.name").unwrap(),
        "A U Thor",
    );
    assert_eq!(repository.local_config_value("gitg.no-such-key"), None);
}

#[test]
fn a_failure_is_explained_only_if_the_repository_is_gone() {
    let fixture = Fixture::new();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    assert!(matches!(repository.explain(GitError::Bare), GitError::Bare));
    fs::remove_dir_all(fixture.join(".git")).unwrap();
    let GitError::Gone { git_dir } = repository.explain(GitError::Bare) else {
        panic!("nothing was explained");
    };
    assert_eq!(git_dir, fixture.join(".git"));
}

/// Check that a repository leads back to itself by its address and when it is read again.
fn assert_stays(repository: &Repository) {
    let location = repository.location();
    let reopened = repository.reopen().expect("read it again");
    assert_eq!(reopened.location(), location);
    assert_eq!(reopened.address(), repository.address());
    if repository.chosen_work_dir().is_none() {
        let opened = Repository::open(repository.address()).expect("open the address");
        assert_eq!(opened.location(), location);
    }
}

fn found(path: PathBuf) -> Repository {
    Repository::discover(&path).expect("find the repository")
}

/// The copy and the original share a git directory, which names the original alone.
#[test]
fn a_linked_worktree_that_was_copied_or_moved_keeps_its_own_directory() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    fixture.git(["worktree", "add", "--quiet", "original"]);
    fixture.write("copied/.git", fixture.read("original/.git"));
    for name in ["copied", "moved"] {
        if name == "moved" {
            fs::rename(fixture.join("original"), fixture.join(name)).expect("move it");
        }
        fixture.write(format!("{name}/deep/file"), "");
        for path in ["", "deep"] {
            let repository = found(fixture.join(name).join(path));
            assert_eq!(repository.address(), fixture.join(name));
            assert_eq!(repository.location().work_dir, Some(fixture.join(name)));
            assert_stays(&repository);
        }
    }
    // The git directory is all that is left to go by.
    let private = found(fixture.join(".git/worktrees/original"));
    assert_stays(&private);
}

#[test]
fn a_repository_with_its_git_directory_elsewhere_keeps_its_working_directory() {
    let fixture = Fixture::empty_directory();
    for name in ["store", "holder/.git"] {
        let work_dir = fixture.join(name.replace('/', "-"));
        let git_dir = fixture.join(name);
        fixture.write(git_dir.with_file_name("other"), "");
        let option = format!("--separate-git-dir={}", git_dir.display());
        fixture.git([
            "init",
            "--quiet",
            &option,
            work_dir.to_str().expect("a path"),
        ]);
        let repository = found(work_dir.clone());
        assert_eq!(repository.location().work_dir, Some(work_dir.clone()));
        assert_eq!(repository.address(), work_dir);
        assert_stays(&repository);
    }
}

/// The working directory lies in another repository, to which it leads.
#[test]
fn a_repository_whose_files_are_elsewhere_is_not_mistaken_for_the_one_around_them() {
    let outer = Fixture::new();
    outer.write("files/file", "");
    let inner = Fixture::new();
    let files = outer.join("files");
    inner.git(["config", "core.worktree", files.to_str().expect("a path")]);
    for path in ["", ".git"] {
        let repository = found(inner.join(path));
        let location = repository.location();
        assert_eq!(location.git_dir, inner.join(".git"));
        assert_eq!(location.work_dir.as_ref(), Some(&files));
        assert!(repository.address().starts_with(inner.path()));
        assert_stays(&repository);
    }
}

#[test]
fn another_working_directory_can_be_chosen_for_a_bare_repository() {
    let bare = Fixture::empty_directory();
    bare.git(["init", "--quiet", "--bare"]);
    let files = Fixture::new();
    let repository = found(bare.path().to_owned());
    let chosen = repository.with_work_dir(files.path()).expect("open it");
    assert_eq!(chosen.location().git_dir, bare.path());
    let work_dir = chosen.location().work_dir.expect("it has one");
    assert_eq!(work_dir, files.path());
    assert_stays(&chosen);
    assert!(chosen.with_work_dir(&bare.join("gone")).is_err());
}

#[test]
fn a_repository_that_another_one_has_replaced_is_gone() {
    let fixture = Fixture::empty_directory();
    let path = fixture.join("here");
    let path = path.to_str().expect("a path");
    let link = |name: &str| {
        let option = format!("--separate-git-dir={}", fixture.join(name).display());
        fixture.git(["init", "--quiet", &option, path]);
    };
    link("first");
    let repository = found(path.into());
    fs::remove_file(fixture.join("here/.git")).expect("unlink the first one");
    link("second");
    assert!(matches!(repository.reopen(), Err(GitError::Gone { .. })));
}
