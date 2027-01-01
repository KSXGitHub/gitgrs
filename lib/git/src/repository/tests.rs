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
