use crate::support::{Daemon, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{CloneOptions, CloneReport, RemoteError, RemoteUrl, clone};
use pretty_assertions::assert_eq;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Clone a repository into a new directory.
fn clone_of(url: &str) -> (Fixture, PathBuf, Result<CloneReport, RemoteError>) {
    let parent = Fixture::empty_directory();
    let destination = parent.join("clone");
    let url = RemoteUrl::parse(url).expect("a URL");
    let report = clone(&url, &destination, CloneOptions::default(), &session());
    (parent, destination, report)
}

/// Repositories that are submodules of each other.
struct Family {
    repositories: Fixture,
    daemon: Daemon,
}

impl Family {
    /// The submodule `outer/inner` has a URL relative to that of `outer`, which is
    /// relative to that of the top, and its commit is on no branch.
    fn new() -> Self {
        let repositories = Fixture::empty_directory();
        let daemon = Daemon::start(repositories.path());
        let family = Self {
            repositories,
            daemon,
        };
        let inner = family.add_repository("inner");
        fs::write(inner.join("file"), "inner").expect("write a file");
        family.commit(&inner);
        let outer = family.add_repository("group/outer");
        family.add_submodule(&outer, "../../inner", "inner", &inner);
        family.commit(&outer);
        let top = family.add_repository("group/top");
        family.add_submodule(&top, "./../outer", "libs/outer", &outer);
        let local = inner.to_str().expect("a temporary path");
        family.add_submodule(&top, local, "refused", &inner);
        family.commit(&top);
        family.git(&outer, &["commit", "-q", "--amend", "-m", "rewritten"]);
        family
    }

    fn git(&self, repository: &Path, arguments: &[&str]) {
        self.repositories.git_in(repository, arguments);
    }

    fn add_repository(&self, name: &str) -> PathBuf {
        let repository = self.repositories.join(name);
        fs::create_dir_all(&repository).expect("create a directory");
        self.git(&repository, &["init", "-q"]);
        for (key, value) in [
            ("user.name", "A U Thor"),
            ("user.email", "author@example.com"),
            ("uploadpack.allowAnySHA1InWant", "true"),
        ] {
            self.git(&repository, &["config", key, value]);
        }
        repository
    }

    fn commit(&self, repository: &Path) {
        self.git(repository, &["add", "--all"]);
        self.git(repository, &["commit", "-q", "-m", "commit"]);
    }

    fn add_submodule(&self, repository: &Path, url: &str, path: &str, source: &Path) {
        let source = source.to_str().expect("a temporary path");
        let allow = ["-c", "protocol.file.allow=always"];
        let add = ["submodule", "--quiet", "add", source, path];
        self.git(repository, &[&allow[..], &add].concat());
        let key = format!("submodule.{path}.url");
        self.git(repository, &["config", "--file", ".gitmodules", &key, url]);
    }
}

#[test]
fn submodules_are_cloned_along_with_their_own() {
    let family = Family::new();
    let (parent, ours, report) = clone_of(&family.daemon.url("group/top"));
    let failures = report.expect("clone").submodule_failures;
    let failures = failures
        .iter()
        .map(|failure| (failure.path.to_string(), failure.error.to_string()))
        .collect::<Vec<_>>();
    let [(path, error)] = failures.as_slice() else {
        panic!("one submodule is refused: {failures:?}");
    };
    assert_eq!(path, "refused");
    assert!(error.contains("does not allow"), "{error}");
    let status = parent.git_in(&ours, ["submodule", "status", "--recursive"]);
    let states = status
        .lines()
        .map(|line| (line.chars().next(), line.split_whitespace().nth(1)))
        .collect::<Vec<_>>();
    let clean = ["libs/outer", "libs/outer/inner"].map(|path| (Some(' '), Some(path)));
    assert_eq!(
        states,
        [&clean[..], &[(Some('-'), Some("refused"))]].concat(),
    );
    assert_eq!(
        parent.git_in(&ours, ["status", "--porcelain", "--ignore-submodules=none"]),
        "",
    );
    let inside = ours.join("libs/outer/inner");
    let file = fs::read(inside.join("file")).expect("it is checked out");
    assert_eq!(file, b"inner");
    assert_eq!(
        parent.git_in(&inside, ["config", "remote.origin.url"]),
        family.daemon.url("inner"),
    );
    parent.git_in(&inside, ["fsck", "--strict"]);
}

/// A repository with a submodule for each name and path, all with the same
/// commit. git refuses to add some of the names, so they are written by hand.
fn with_submodules(submodules: &[(&str, &str)], url: &str, commit: &str) -> Fixture {
    let repository = Fixture::new();
    let modules = submodules
        .iter()
        .map(|(name, path)| format!("[submodule \"{name}\"]\npath = {path}\nurl = {url}\n"));
    repository.write(".gitmodules", modules.collect::<String>());
    repository.git(["add", ".gitmodules"]);
    for (_, path) in submodules {
        let entry = format!("160000,{commit},{path}");
        repository.git(["update-index", "--add", "--cacheinfo", &entry]);
    }
    repository.git(["commit", "--quiet", "-m", "submodules"]);
    repository
}

/// One that is not to be updated and one that no commit names are no failures, as
/// for git.
#[test]
fn a_submodule_that_is_not_to_be_cloned_is_left_out() {
    let submodules = [("unwanted", "unwanted")];
    let source = with_submodules(&submodules, "/nowhere", &"1".repeat(40));
    let config = source.read(".gitmodules");
    let config = String::from_utf8(config).expect("plain text");
    let removed = "[submodule \"removed\"]\npath = removed\nurl = /nowhere\n";
    source.write(".gitmodules", format!("{config}update = none\n{removed}"));
    source.git(["add", ".gitmodules"]);
    source.git(["commit", "--quiet", "-m", "update"]);
    let (_parent, ours, report) = clone_of(source.path().to_str().expect("a temporary path"));
    let report = report.expect("clone");
    assert!(report.submodule_failures.is_empty(), "{report:?}");
    assert!(!ours.join(".git/modules").exists());
}

#[test]
fn a_failure_further_down_names_the_whole_path() {
    let outer = with_submodules(&[("missing", "missing")], "/nowhere", &"1".repeat(40));
    let commit = outer.git(["rev-parse", "HEAD"]);
    let daemon = Daemon::start(outer.path());
    let source = with_submodules(&[("outer", "libs/outer")], &daemon.url(".git"), &commit);
    let (_parent, _, report) = clone_of(source.path().to_str().expect("a temporary path"));
    let failures = report.expect("clone").submodule_failures;
    let paths = failures.iter().map(|failure| failure.path.to_string());
    assert_eq!(paths.collect::<Vec<_>>(), ["libs/outer/missing"]);
}

/// What is in the `hooks` or in the `refs` of a submodule has a meaning there.
#[test]
fn a_submodule_cannot_be_within_the_git_directory_of_another_one() {
    let inner = Fixture::new();
    let commit = inner.commit_file("file", "1", "one");
    let daemon = Daemon::start(inner.path());
    let submodules = [("first", "one"), ("first/hooks", "two")];
    let source = with_submodules(&submodules, &daemon.url(".git"), &commit);
    let source = source.path().to_str().expect("a temporary path");
    let (_parent, ours, report) = clone_of(source);
    let failures = report.expect("clone").submodule_failures;
    let [failure] = failures.as_slice() else {
        panic!("one submodule is refused: {failures:?}");
    };
    assert_eq!(failure.path, "two");
    assert!(
        matches!(failure.error, RemoteError::ForbiddenSubmodulePath { .. }),
        "{failure:?}",
    );
    assert!(ours.join("one/file").exists());
    assert!(!ours.join(".git/modules/first/hooks/HEAD").exists());
}

/// The name of a submodule is the path of its git directory, and the other side
/// chose it.
#[test]
fn a_submodule_cannot_leave_the_directory_of_the_modules() {
    let inner = Fixture::new();
    let commit = inner.commit_file("file", "1", "one");
    let daemon = Daemon::start(inner.path());
    let submodules = [("../../outside", "module")];
    let source = with_submodules(&submodules, &daemon.url(".git"), &commit);
    let source = source.path().to_str().expect("a temporary path");
    let (_parent, ours, report) = clone_of(source);
    let failures = report.map(|report| report.submodule_failures.len());
    assert!(!matches!(failures, Ok(0)), "{failures:?}");
    assert!(!ours.join("outside").exists());
    assert!(!ours.join(".git/outside").exists());
}

/// Without a log, a commit that a reset takes off a branch cannot be found again.
#[test]
fn a_submodule_keeps_logs_of_its_refs() {
    let family = Family::new();
    let (_parent, destination, report) = clone_of(&family.daemon.url("group/top"));
    report.expect("clone");
    for name in ["libs/outer", "libs/outer/inner"] {
        let submodule = destination.join(name);
        let ask = |arguments: &[&str]| family.repositories.git_in(&submodule, arguments);
        assert_eq!(ask(&["config", "core.logAllRefUpdates"]), "true", "{name}");
        assert_eq!(
            ask(&["reflog", "-1", "--format=%H"]),
            ask(&["rev-parse", "HEAD"]),
        );
    }
}
