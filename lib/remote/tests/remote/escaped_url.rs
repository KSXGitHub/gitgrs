//! URLs whose path has percent escapes.

use crate::{
    clone::Twins,
    support::{follower, open, origin, push, ref_name, session},
};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    CloneOptions, FetchOptions, PushOptions, PushSource, PushSpec, PushStatus, fetch,
};
use pretty_assertions::assert_eq;

/// A repository in a directory whose name has a blank and a percent sign, and its URL.
fn source() -> (Fixture, String) {
    let place = Fixture::empty_directory();
    place.git(["init", "--quiet", "--bare", "a 100%25 name"]);
    let url = format!("file://{}/a%20100%2525%20name", place.path().display());
    (place, url)
}

#[test]
fn a_repository_on_this_machine_is_found_by_an_escaped_url() {
    let (place, url) = source();
    let local = follower(&url);
    let tip = local.commit_file("file", "1", "one");
    let spec = PushSpec {
        source: Some(PushSource::Ref(ref_name("refs/heads/main"))),
        destination: ref_name("refs/heads/main"),
        force: false,
        expected: None,
    };
    let options = PushOptions::default();
    let report = push(&open(&local), &origin(), &[spec], &options, &session()).expect("push");
    assert_eq!(report.refs[0].status, PushStatus::Updated);
    let other = follower(&url);
    let options = FetchOptions::default();
    fetch(&open(&other), &origin(), options, &session()).expect("fetch");
    assert_eq!(other.git(["rev-parse", "origin/main"]), tip);
    let directory = place.join("a 100%25 name");
    assert_eq!(place.git_in(&directory, ["rev-parse", "main"]), tip);
    Twins::of(&url, CloneOptions::default());
}
