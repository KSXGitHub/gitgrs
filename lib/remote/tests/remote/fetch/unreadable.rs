//! Histories with a signature that git reads, and that the library does not.

use super::url;
use crate::support::{follower, open, origin, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{FetchOptions, RemoteError, RemoteResult, fetch};
use pretty_assertions::assert_eq;

/// Add a commit whose author or committer is `bad`. Returns its id.
fn commit_by(source: &Fixture, bad: &str, is_author: bool) -> String {
    let good = "A U Thor <author@example.com> 1600000000 +0000";
    let (author, committer) = if is_author { (bad, good) } else { (good, bad) };
    let tree = source.git(["rev-parse", "HEAD^{tree}"]);
    let parent = source.git(["rev-parse", "HEAD"]);
    let text =
        format!("tree {tree}\nparent {parent}\nauthor {author}\ncommitter {committer}\n\nOdd\n");
    source.write(".git/odd-commit", &text);
    let id = source.git([
        "hash-object",
        "-t",
        "commit",
        "--literally",
        "-w",
        ".git/odd-commit",
    ]);
    source.git(["update-ref", "HEAD", &id]);
    id
}

fn try_fetch(follower: &Fixture) -> RemoteResult<()> {
    let options = FetchOptions::default();
    fetch(&open(follower), &origin(), options, &session()).map(|_| ())
}

#[track_caller]
fn assert_blamed(follower: &Fixture, odd: &str, expected: &str) {
    let error = try_fetch(follower).expect_err("the library cannot read it");
    let RemoteError::UnreadableCommit { commit, remedy } = error else {
        panic!("{error:?}");
    };
    assert_eq!(commit.to_string(), odd);
    assert!(remedy.contains(expected), "{remedy}");
}

const WITHOUT_BRACKET: &str = "A U Thor <author@example.com 1600000000 +0000";
const ODD_ZONE: &str = "A U Thor <author@example.com> 1600000000 +07:00";

#[test]
fn a_commit_below_good_ones_is_named_and_the_remedy_helps() {
    for (bad, is_author) in [(WITHOUT_BRACKET, true), (ODD_ZONE, false)] {
        let source = Fixture::new();
        source.commit_file("file", "1", "one");
        let odd = commit_by(&source, bad, is_author);
        source.commit_file("file", "2", "two");
        let follower = follower(&url(&source));
        follower.git(["fetch", "--quiet", "origin"]);
        source.commit_file("file", "3", "three");
        assert_blamed(&follower, &odd, "git commit-graph write --reachable");
        follower.git(["commit-graph", "write", "--reachable"]);
        try_fetch(&follower).expect("fetch");
        assert_eq!(
            follower.git(["log", "-1", "--format=%s", "origin/main"]),
            "three",
        );
    }
}

#[test]
fn a_tip_is_named_whether_it_was_here_or_arrives() {
    for was_here in [true, false] {
        let source = Fixture::new();
        source.commit_file("file", "1", "one");
        let follower = follower(&url(&source));
        follower.git(["fetch", "--quiet", "origin"]);
        let odd = commit_by(&source, WITHOUT_BRACKET, true);
        if was_here {
            follower.git(["fetch", "--quiet", "origin"]);
            source.commit_file("file", "2", "two");
        }
        assert_blamed(&follower, &odd, "git fetch in a terminal instead");
    }
}

/// Another failure is not blamed on such a commit.
#[test]
fn a_remote_that_is_gone_is_told_as_ever() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    commit_by(&source, WITHOUT_BRACKET, true);
    let follower = follower(&url(&source));
    follower.git(["fetch", "--quiet", "origin"]);
    follower.git(["remote", "set-url", "origin", "/no/such/place"]);
    let error = try_fetch(&follower).expect_err("there is no repository");
    assert!(
        matches!(error, RemoteError::RepositoryNotFound { .. }),
        "{error:?}",
    );
}
