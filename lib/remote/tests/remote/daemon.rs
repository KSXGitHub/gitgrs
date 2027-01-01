use crate::support::{Daemon, follower, open, origin, ref_name, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    FetchOptions, PushOptions, PushSource, PushSpec, PushStatus, RemoteError, fetch, push,
};
use pretty_assertions::assert_eq;

fn fetch_into(fixture: &Fixture) -> Result<usize, RemoteError> {
    let repository = open(fixture);
    let report = fetch(&repository, &origin(), FetchOptions::default(), &session());
    report.map(|report| report.updates.len())
}

#[test]
fn fetching_and_pushing_work() {
    let root = Fixture::empty_directory();
    root.git([
        "init",
        "--quiet",
        "--bare",
        "--initial-branch=main",
        "a.git",
    ]);
    let daemon = Daemon::start(root.path());
    let writer = follower(&daemon.url("a.git"));
    writer.commit_file("file", "1", "one");
    let spec = PushSpec {
        source: Some(PushSource::Ref(ref_name("refs/heads/main"))),
        destination: ref_name("refs/heads/main"),
        force: false,
        expected: None,
    };
    let options = PushOptions::default();
    let report = push(&open(&writer), &origin(), &[spec], &options, &session()).expect("push");
    assert_eq!(report.refs[0].status, PushStatus::Updated);
    let reader = follower(&daemon.url("a.git"));
    assert_eq!(fetch_into(&reader).expect("fetch"), 1);
    assert_eq!(
        reader.git(["rev-parse", "origin/main"]),
        writer.git(["rev-parse", "main"]),
    );
    assert_eq!(fetch_into(&reader).expect("fetch nothing"), 0);
}

#[test]
fn the_daemon_explains_why_it_refuses() {
    let root = Fixture::empty_directory();
    let daemon = Daemon::start(root.path());
    let error = fetch_into(&follower(&daemon.url("nowhere.git"))).expect_err("nothing there");
    assert!(
        matches!(&error, RemoteError::Server { message } if message.contains("/nowhere.git")),
        "{error:?}",
    );
}
