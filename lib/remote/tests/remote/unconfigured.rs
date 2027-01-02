//! Operations if no user is configured, or a user whose name has characters that a log cannot
//! hold.

use crate::support::{bare, follower, open, origin, push, ref_name, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{FetchOptions, PushOptions, PushSource, PushSpec, PushStatus, fetch};
use pretty_assertions::assert_eq;

/// No configured name, and a name from which git leaves out `<` and `>`.
const NAMES: [Option<&str>; 2] = [None, Some("John <J> Smith")];

fn name_user(repository: &Fixture, name: Option<&str>) {
    for key in ["user.name", "user.email"] {
        // This fails if the key is not set, as in a bare repository.
        repository.try_git_in(repository.path(), ["config", "--unset", key]);
    }
    if let Some(name) = name {
        repository.git(["config", "user.name", name]);
        repository.git(["config", "user.email", "j@example.com"]);
    }
}

fn reflog(repository: &Fixture, name: &str) -> String {
    repository.git(["reflog", "--format=%gs", name])
}

#[test]
fn a_fetch_is_recorded() {
    for name in NAMES {
        let source = Fixture::new();
        source.commit_file("file", "1", "one");
        let local = follower(source.path().to_str().expect("a temporary path"));
        name_user(&local, name);
        fetch(
            &open(&local),
            &origin(),
            FetchOptions::default(),
            &session(),
        )
        .expect("fetch");
        assert_eq!(reflog(&local, "refs/remotes/origin/main"), "fetch: origin");
    }
}

#[test]
fn a_push_is_recorded_on_both_sides() {
    for name in NAMES {
        let remote = bare();
        remote.git(["config", "core.logAllRefUpdates", "true"]);
        let local = follower(remote.path().to_str().expect("a temporary path"));
        local.commit_file("file", "1", "one");
        name_user(&local, name);
        name_user(&remote, name);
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
}
