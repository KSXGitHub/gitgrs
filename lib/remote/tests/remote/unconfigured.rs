//! Operations of somebody whom the repository does not name.

use crate::support::{bare, follower, open, origin, ref_name, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{FetchOptions, PushOptions, PushSource, PushSpec, PushStatus, fetch, push};
use pretty_assertions::assert_eq;

fn forget_user(repository: &Fixture) {
    for key in ["user.name", "user.email"] {
        repository.git(["config", "--unset", key]);
    }
}

fn reflog(repository: &Fixture, name: &str) -> String {
    repository.git(["reflog", "--format=%gs", name])
}

#[test]
fn a_fetch_is_recorded() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let local = follower(source.path().to_str().expect("a temporary path"));
    forget_user(&local);
    fetch(
        &open(&local),
        &origin(),
        FetchOptions::default(),
        &session(),
    )
    .expect("fetch");
    assert_eq!(reflog(&local, "refs/remotes/origin/main"), "fetch: origin");
}

#[test]
fn a_push_is_recorded_on_both_sides() {
    let remote = bare();
    remote.git(["config", "core.logAllRefUpdates", "true"]);
    let local = follower(remote.path().to_str().expect("a temporary path"));
    local.commit_file("file", "1", "one");
    forget_user(&local);
    let main = ref_name("refs/heads/main");
    let spec = PushSpec {
        source: Some(PushSource::Ref(main.clone())),
        destination: main,
        force: false,
        expected: None,
    };
    let options = PushOptions::default();
    let report = push(&open(&local), &origin(), &[spec], &options, &session()).expect("push");
    assert_eq!(report.refs[0].status, PushStatus::Updated);
    assert_eq!(reflog(&remote, "refs/heads/main"), "push");
    assert!(!reflog(&local, "refs/remotes/origin/main").is_empty());
}
