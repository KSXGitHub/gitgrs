use crate::support::{bare, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{CloneOptions, CloneReport, RemoteError, RemoteUrl, Session, clone};
use pretty_assertions::assert_eq;
use std::{fs, path::Path};

fn url(text: &str) -> RemoteUrl {
    RemoteUrl::parse(text).expect("a URL")
}

fn path(fixture: &Fixture) -> &str {
    fixture.path().to_str().expect("a temporary path")
}

/// A clone in the directory `ours`, and one that git made in `theirs`.
struct Twins(Fixture);

impl Twins {
    /// Clone both ways, and compare what the clones have in common.
    fn of(source: &str, options: CloneOptions) -> (Self, CloneReport) {
        let twins = Self(Fixture::empty_directory());
        let report =
            clone(&url(source), &twins.0.join("ours"), options, &session()).expect("clone");
        let mut arguments = vec!["clone", "--quiet", "--recurse-submodules", source, "theirs"];
        if options.bare {
            arguments.push("--bare");
        }
        twins.0.git(arguments);
        for question in [
            &["for-each-ref"][..],
            &["config", "--local", "--get-regexp", r"^(remote|branch)\."],
            &["rev-list", "--all", "--objects"],
        ] {
            assert_eq!(twins.ours(question), twins.theirs(question), "{question:?}");
        }
        let head = |name: &str| {
            twins
                .0
                .try_git_in(&twins.0.join(name), ["symbolic-ref", "HEAD"])
                .stdout
        };
        assert_eq!(head("ours"), head("theirs"));
        twins.ours(&["fsck", "--strict"]);
        (twins, report)
    }

    fn ours(&self, arguments: &[&str]) -> String {
        self.0.git_in(&self.0.join("ours"), arguments)
    }

    fn theirs(&self, arguments: &[&str]) -> String {
        self.0.git_in(&self.0.join("theirs"), arguments)
    }
}

#[test]
fn a_clone_checks_out_the_branch_that_the_remote_has() {
    let source = Fixture::new();
    source.commit_file("dir/file", "1", "one");
    source.git(["branch", "other"]);
    source.git(["checkout", "-q", "-b", "group/current"]);
    source.commit_file("dir/file", "2", "two");
    source.git(["tag", "-a", "-m", "annotated", "v1"]);
    let (twins, report) = Twins::of(path(&source), CloneOptions::default());
    assert_eq!(twins.0.read("ours/dir/file"), b"2");
    let reflog = ["reflog", "--format=%H %gs"];
    assert_eq!(twins.ours(&reflog), twins.theirs(&reflog));
    assert_eq!(twins.ours(&["status", "--porcelain"]), "");
    assert_eq!(
        twins.ours(&["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/group/current",
    );
    let work_dir = report.repository.work_dir().expect("it is not bare");
    assert_eq!(work_dir, twins.0.join("ours"));
}

#[test]
fn a_bare_clone_has_the_branches_as_its_own() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["branch", "other"]);
    let options = CloneOptions { bare: true };
    let (twins, _) = Twins::of(path(&source), options);
    assert_eq!(
        twins.ours(&["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main\nrefs/heads/other",
    );
}

#[test]
fn an_empty_repository_gives_the_name_of_its_branch() {
    let source = bare();
    source.git(["symbolic-ref", "HEAD", "refs/heads/trunk"]);
    let (twins, _) = Twins::of(path(&source), CloneOptions::default());
    assert_eq!(twins.ours(&["symbolic-ref", "HEAD"]), "refs/heads/trunk");
}

#[test]
fn a_detached_head_stays_detached_unless_a_branch_is_there() {
    let source = Fixture::new();
    let first = source.commit_file("file", "1", "one");
    source.commit_file("file", "2", "two");
    source.git(["checkout", "-q", &first]);
    let (twins, _) = Twins::of(path(&source), CloneOptions::default());
    assert_eq!(twins.ours(&["rev-parse", "HEAD"]), first);
    assert_eq!(twins.0.read("ours/file"), b"1");
}

#[test]
fn a_clone_takes_on_the_kind_of_object_ids() {
    let source = Fixture::empty_directory();
    source.git(["init", "-q", "--object-format=sha256"]);
    source.git(["config", "user.name", "A U Thor"]);
    source.git(["config", "user.email", "author@example.com"]);
    source.commit_file("file", "1", "one");
    let (twins, _) = Twins::of(path(&source), CloneOptions::default());
    assert_eq!(twins.ours(&["rev-parse", "--show-object-format"]), "sha256");
}

fn fail(source: &str, destination: &Path, session: &Session) -> RemoteError {
    clone(&url(source), destination, CloneOptions::default(), session)
        .expect_err("there is nothing to clone")
}

#[test]
fn a_failed_clone_leaves_what_was_there_before() {
    let directory = Fixture::empty_directory();
    let error = fail("/nowhere/at/all", &directory.join("a/b"), &session());
    assert!(matches!(error, RemoteError::RepositoryNotFound { .. }));
    assert!(!directory.join("a").exists());
    fs::create_dir(directory.join("empty")).expect("create a directory");
    fail("/nowhere/at/all", &directory.join("empty"), &session());
    let entries = fs::read_dir(directory.join("empty")).expect("it is still there");
    assert_eq!(entries.count(), 0);
}

#[test]
fn a_destination_with_files_in_it_is_not_touched() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let directory = Fixture::empty_directory();
    directory.write("full/mine", "mine");
    let error = fail(path(&source), &directory.join("full"), &session());
    assert!(matches!(error, RemoteError::DestinationNotEmpty { .. }));
    assert_eq!(directory.read("full/mine"), b"mine");
    assert!(!directory.join("full/.git").exists());
}
