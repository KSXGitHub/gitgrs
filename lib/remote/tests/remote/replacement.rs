//! A reference below `refs/replace/` changes what a repository shows, and not
//! what it sends.

use crate::support::{bare, follower, open, origin, push, ref_name, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{FetchOptions, PushOptions, PushSource, PushSpec, fetch};
use pretty_assertions::assert_eq;

const WITHOUT_REPLACEMENTS: &str = "--no-replace-objects";

/// Replace the last commit of the repository by one that has the older file and no
/// parent, and the tag of the last commit by one of that replacement.
fn replace(fixture: &Fixture) {
    fixture.commit_file("file", "1", "one");
    fixture.commit_file("file", "2", "two");
    fixture.git(["tag", "-a", "-m", "right", "tag"]);
    let replacement = fixture.git(["commit-tree", "HEAD~1^{tree}", "-m", "replacement"]);
    fixture.git(["tag", "-a", "-m", "wrong", "other", &replacement]);
    fixture.git(["replace", "HEAD", &replacement]);
    fixture.git(["replace", "tag", "other"]);
    fixture.git(["tag", "-d", "other"]);
}

/// The objects that a branch needs.
fn objects_of(fixture: &Fixture, name: &str) -> String {
    let listed = [
        WITHOUT_REPLACEMENTS,
        "rev-list",
        "--objects",
        "--no-object-names",
        name,
    ];
    fixture.git(listed)
}

#[test]
fn a_push_sends_what_was_replaced() {
    let remote = bare();
    let local = follower(remote.path().to_str().expect("a temporary path"));
    replace(&local);
    let name = ref_name("refs/heads/main");
    let spec = PushSpec {
        source: Some(PushSource::Ref(name.clone())),
        destination: name,
        force: false,
        expected: None,
    };
    let options = PushOptions::default();
    let report = push(&open(&local), &origin(), &[spec], &options, &session());
    assert_eq!(report.expect("push").rejected().count(), 0);
    remote.git(["fsck", "--strict"]);
    assert_eq!(objects_of(&remote, "main"), objects_of(&local, "main"));
}

#[test]
fn a_fetch_from_a_local_repository_gets_what_was_replaced() {
    let remote = Fixture::new();
    replace(&remote);
    let local = follower(remote.path().to_str().expect("a temporary path"));
    let options = FetchOptions::default();
    fetch(&open(&local), &origin(), options, &session()).expect("fetch");
    local.git(["fsck", "--strict"]);
    let name = "refs/remotes/origin/main";
    assert_eq!(objects_of(&local, name), objects_of(&remote, "main"));
    assert_eq!(local.git(["tag"]), "tag");
}
