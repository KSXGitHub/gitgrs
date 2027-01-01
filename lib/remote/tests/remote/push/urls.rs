//! Remotes with several URLs to push to, compared with what git does.

use super::{MAIN, deletion, spec, statuses};
use crate::support::{Hooks, bare, environment, follower, open, origin, refs, session};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    HookCall, HookOutcome, HookRunner, PushAttempt, PushOptions, PushSpec, PushStatus, Rejection,
    RemoteError, RemoteResult, Session, push,
};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, io, sync::Arc};

const TRACKING: &str = "refs/remotes/origin/main";

/// A repository with one commit whose remote has two URLs.
struct Scene {
    local: Fixture,
    remotes: [Fixture; 2],
}

impl Scene {
    fn new() -> Self {
        let remotes = [bare(), bare()];
        let local = follower("/nowhere");
        local.commit_file("file", "1", "one");
        for remote in &remotes {
            let url = remote.path().to_str().expect("a temporary path");
            local.git(["config", "--add", "remote.origin.pushurl", url]);
        }
        Self { local, remotes }
    }

    /// What happened at each URL: the status, or else the error.
    fn push(&self, spec: PushSpec) -> Vec<Result<PushStatus, String>> {
        let options = PushOptions {
            hooks: Some(Arc::new(Hooks)),
            ..PushOptions::default()
        };
        let attempts = push(&open(&self.local), &origin(), &[spec], &options, &session());
        let attempts = attempts.expect("push");
        let urls = attempts
            .iter()
            .map(|attempt| attempt.remote_url.to_string());
        let expected = self
            .local
            .git(["remote", "get-url", "--push", "--all", "origin"]);
        assert_eq!(urls.collect::<Vec<_>>().join("\n"), expected);
        let outcomes = attempts.into_iter().map(|attempt| attempt.outcome);
        outcomes
            .map(|outcome| match outcome {
                Ok(report) => Ok(statuses(&report).remove(0)),
                Err(error) => Err(error.to_string()),
            })
            .collect()
    }

    fn all_refs(&self) -> [String; 3] {
        [&self.local, &self.remotes[0], &self.remotes[1]].map(refs)
    }

    /// Where the remote-tracking branch has been, if it is there.
    fn reflog(&self) -> Vec<u8> {
        let arguments = ["reflog", "--format=%H", TRACKING];
        self.local.try_git_in(self.local.path(), arguments).stdout
    }
}

/// Push from one scene with git and from another one with this crate, both of
/// which `prepare` has changed, and compare the refs that this leaves.
fn compare(
    prepare: impl Fn(&Scene),
    spec: PushSpec,
    refspec: &str,
) -> Vec<Result<PushStatus, String>> {
    let [ours, theirs] = [Scene::new(), Scene::new()];
    for scene in [&ours, &theirs] {
        prepare(scene);
    }
    let outcomes = ours.push(spec);
    let output = theirs
        .local
        .try_git_in(theirs.local.path(), ["push", "--quiet", "origin", refspec]);
    let is_complete = outcomes
        .iter()
        .all(|outcome| outcome == &Ok(PushStatus::Updated));
    assert_eq!(is_complete, output.status.success());
    assert_eq!(ours.all_refs(), theirs.all_refs());
    assert_eq!(ours.reflog(), theirs.reflog());
    outcomes
}

const UPDATED: Result<PushStatus, String> = Ok(PushStatus::Updated);

#[test]
fn every_url_gets_what_is_pushed() {
    let outcomes = compare(|_| (), spec(MAIN, MAIN), "main");
    assert_eq!(outcomes, [UPDATED; 2]);
}

/// The remote-tracking branch moves as soon as one of the repositories has the
/// commit.
#[test]
fn a_repository_that_refuses_a_push_does_not_keep_it_from_the_other_one() {
    let refused = || {
        let reason = "pre-receive hook declined".to_owned();
        Ok(PushStatus::Rejected(Rejection::Remote(reason)))
    };
    for (refusing, expected) in [(0, [refused(), UPDATED]), (1, [UPDATED, refused()])] {
        let install = |scene: &Scene| {
            let hooks = scene.remotes[refusing].join("hooks");
            Hooks::install(&hooks, "pre-receive", "cat > /dev/null; exit 1");
        };
        assert_eq!(compare(install, spec(MAIN, MAIN), "main"), expected);
    }
}

#[test]
fn a_ref_is_deleted_wherever_it_is() {
    let publish_in_second = |scene: &Scene| {
        let url = scene.remotes[1].path().to_str().expect("a temporary path");
        scene.local.git(["push", "--quiet", url, "main:topic"]);
        let tracking = "refs/remotes/origin/topic";
        scene.local.git(["update-ref", tracking, "main"]);
    };
    let outcomes = compare(publish_in_second, deletion("refs/heads/topic"), ":topic");
    let missing = Ok(PushStatus::Rejected(Rejection::NotFound));
    assert_eq!(outcomes, [missing, UPDATED]);
}

#[test]
fn the_hook_decides_about_each_url() {
    let install = |scene: &Scene| {
        let first = scene.remotes[0].path().display();
        let script = format!(r#"cat > /dev/null; test "$2" != "{first}""#);
        Hooks::install(&scene.local.join(".git/hooks"), "pre-push", &script);
    };
    let outcomes = compare(install, spec(MAIN, MAIN), "main");
    let refused = "the pre-push hook refused the push: ".to_owned();
    assert_eq!(outcomes, [Err(refused), UPDATED]);
}

/// Give the remote these URLs, and none for pushing alone. In a URL and in a rule,
/// `{0}` and `{1}` are the repositories of the scene.
fn configure(scene: &Scene, urls: &[&str], rules: &[(&str, &str, &str)]) {
    let fill = |text: &str| {
        let [first, second] = scene.remotes.each_ref().map(Fixture::path);
        text.replace("{0}", &first.display().to_string())
            .replace("{1}", &second.display().to_string())
    };
    for key in ["remote.origin.url", "remote.origin.pushurl"] {
        scene.local.git(["config", "--unset-all", key]);
    }
    for url in urls {
        let url = fill(url);
        scene
            .local
            .git(["config", "--add", "remote.origin.url", &url]);
    }
    for (base, key, prefix) in rules {
        let key = format!("url.{}.{key}", fill(base));
        scene.local.git(["config", "--add", &key, &fill(prefix)]);
    }
}

/// Compare what this crate pushes to with what git pushes to, and say how many URLs
/// that are.
fn count_pushed(urls: &[&str], rules: &[(&str, &str, &str)]) -> usize {
    let configure = |scene: &Scene| configure(scene, urls, rules);
    let outcomes = compare(configure, spec(MAIN, MAIN), "main");
    assert!(outcomes.iter().all(|outcome| *outcome == UPDATED));
    outcomes.len()
}

#[test]
fn a_rule_for_pushing_that_applies_to_one_url_leaves_out_the_others() {
    let rules = [("{1}", "pushInsteadOf", "none:")];
    for urls in [["{0}", "none:/."], ["none:/.", "{0}"]] {
        assert_eq!(count_pushed(&urls, &rules), 1);
    }
}

/// The rule applies although it changes nothing.
#[test]
fn a_rule_for_pushing_to_the_same_url_leaves_out_the_others() {
    let rules = [("{0}", "pushInsteadOf", "{0}")];
    assert_eq!(count_pushed(&["{0}", "{1}"], &rules), 1);
}

#[test]
fn every_url_that_a_rule_for_pushing_applies_to_gets_the_push() {
    let rules = [
        ("{0}", "pushInsteadOf", "one:x"),
        ("{1}", "pushInsteadOf", "two:x"),
    ];
    assert_eq!(count_pushed(&["one:x", "/nowhere", "two:x"], &rules), 2);
}

#[test]
fn every_url_gets_the_push_if_no_rule_for_pushing_applies() {
    let unrelated = ("/nowhere", "pushInsteadOf", "other:x");
    assert_eq!(count_pushed(&["{0}", "{1}"], &[unrelated]), 2);
    let rules = [unrelated, ("{1}", "insteadOf", "two:x")];
    assert_eq!(count_pushed(&["{0}", "two:x"], &rules), 2);
}

#[test]
fn the_rule_with_the_longest_prefix_applies_and_the_first_of_several() {
    let [short, long] = [
        ("/nowhere", "pushInsteadOf", "one:"),
        ("{0}", "pushInsteadOf", "one:/a"),
    ];
    let other = ("{1}", "pushInsteadOf", "one:/a");
    for rules in [[short, long, other], [long, other, short]] {
        assert_eq!(count_pushed(&["one:/a", "{1}"], &rules), 1);
    }
}

#[test]
fn a_rule_for_pushing_does_not_apply_if_there_is_a_url_for_pushing_alone() {
    let configure = |scene: &Scene| {
        configure(scene, &["{0}"], &[("{1}", "pushInsteadOf", "{0}")]);
        let first = scene.remotes[0].path().to_str().expect("a temporary path");
        scene.local.git(["config", "remote.origin.pushurl", first]);
    };
    let outcomes = compare(configure, spec(MAIN, MAIN), "main");
    assert_eq!(outcomes, [UPDATED]);
}

/// git 2.43 takes the empty value for a URL, and newer versions do what this crate does.
#[test]
fn a_rule_for_pushing_does_not_apply_to_a_url_that_an_empty_one_clears() {
    let scene = Scene::new();
    let rules = [("{1}", "pushInsteadOf", "none:")];
    configure(&scene, &["none:/.", "", "{0}"], &rules);
    let specs = [spec(MAIN, MAIN)];
    let options = PushOptions::default();
    let outcome = push(&open(&scene.local), &origin(), &specs, &options, &session());
    outcome.expect("push");
    let tip = scene.local.git(["rev-parse", "main"]);
    assert_eq!(
        scene.remotes.each_ref().map(refs),
        [format!("{MAIN} {tip}"), String::new()],
    );
}

/// The URL that the rule replaces is not where the user wants to push.
#[test]
fn a_rule_for_pushing_that_makes_an_invalid_url_is_an_error() {
    let scene = Scene::new();
    let rules = [("ssh://host:99999/", "pushInsteadOf", "{0}")];
    configure(&scene, &["{0}"], &rules);
    let options = PushOptions::default();
    let specs = [spec(MAIN, MAIN)];
    let outcome = push(&open(&scene.local), &origin(), &specs, &options, &session());
    let error = outcome.expect_err("there is no such port");
    assert!(matches!(error, RemoteError::InvalidUrl { .. }), "{error:?}");
    assert_eq!(scene.remotes.each_ref().map(refs), ["", ""]);
}

/// git stops at a URL that it cannot connect to.
#[test]
fn a_repository_that_is_missing_does_not_keep_the_push_from_the_other_one() {
    let scene = Scene::new();
    let [first, second] = &scene.remotes;
    fs::remove_file(first.join("HEAD")).expect("every repository has this file");
    let missing = format!("there is no repository at {}", first.path().display());
    assert_eq!(scene.push(spec(MAIN, MAIN)), [Err(missing), UPDATED]);
    let tip = scene.local.git(["rev-parse", TRACKING]);
    assert_eq!(refs(second), format!("{MAIN} {tip}"));
}

/// Cancels the push to one URL, and fails like a hook that this stops.
struct CancelsAt {
    url: String,
    cancel: Cancel,
}

impl HookRunner for CancelsAt {
    fn run(&self, call: &HookCall) -> io::Result<HookOutcome> {
        if call.arguments.iter().any(|argument| *argument == self.url) {
            self.cancel.cancel();
            return Err(io::Error::other("stopped"));
        }
        Ok(HookOutcome::absent())
    }
}

/// Cancel the push to one of the URLs of a scene.
fn cancel_at(scene: &Scene, number: usize) -> RemoteResult<Vec<PushAttempt>> {
    let session = session();
    let hooks = CancelsAt {
        url: scene.remotes[number].path().display().to_string(),
        cancel: session.cancel.clone(),
    };
    let options = PushOptions {
        hooks: Some(Arc::new(hooks)),
        ..PushOptions::default()
    };
    let specs = [spec(MAIN, MAIN)];
    push(&open(&scene.local), &origin(), &specs, &options, &session)
}

#[test]
fn a_cancellation_ends_the_push_to_all_urls() {
    let scene = Scene::new();
    let error = cancel_at(&scene, 0).expect_err("cancelled");
    assert!(matches!(error, RemoteError::Cancelled), "{error:?}");
    assert_eq!(scene.remotes.each_ref().map(refs), ["", ""]);
}

#[test]
fn a_later_cancellation_tells_what_was_pushed_before() {
    let scene = Scene::new();
    let url = scene.remotes[1].path().to_str().expect("a temporary path");
    // One more attempt that is not made.
    scene
        .local
        .git(["config", "--add", "remote.origin.pushurl", url]);
    let attempts = cancel_at(&scene, 1).expect("the first push is over");
    let [first, second] = attempts.as_slice() else {
        panic!("{attempts:?}");
    };
    let report = first.outcome.as_ref().expect("it was not cancelled");
    assert_eq!(statuses(report), [PushStatus::Updated]);
    assert!(
        matches!(second.outcome, Err(RemoteError::Cancelled)),
        "{second:?}",
    );
    let tip = scene.local.git(["rev-parse", TRACKING]);
    assert_eq!(
        scene.remotes.each_ref().map(refs),
        [format!("{MAIN} {tip}"), String::new()],
    );
}

#[test]
fn a_remote_without_a_url_is_an_error() {
    let local = Fixture::new();
    local.git(["config", "remote.origin.prune", "true"]);
    let options = PushOptions::default();
    let error = push(&open(&local), &origin(), &[], &options, &session());
    let error = error.expect_err("there is nowhere to push to");
    assert!(
        matches!(error, RemoteError::UnknownRemote { .. }),
        "{error:?}",
    );
}

/// The tests run in another directory, as the program does.
#[test]
fn a_relative_path_starts_at_the_working_directory() {
    let scene = Scene::new();
    let [first, second] = &scene.remotes;
    let name = first.path().file_name().and_then(|name| name.to_str());
    let url = format!("../{}", name.expect("a plain name"));
    assert_eq!(first.path().parent(), scene.local.path().parent());
    scene
        .local
        .git(["config", "--unset-all", "remote.origin.pushurl"]);
    scene.local.git(["config", "remote.origin.pushurl", &url]);
    assert_eq!(scene.push(spec(MAIN, MAIN)), [UPDATED]);
    let tip = scene.local.git(["rev-parse", "HEAD"]);
    assert_eq!(refs(first), format!("{MAIN} {tip}"));
    assert_eq!(refs(second), "");
}

#[test]
fn a_path_can_start_at_the_home_directory() {
    let scene = Scene::new();
    let [remote, _] = &scene.remotes;
    let home = remote.path().parent().expect("a directory above it");
    let name = remote.path().strip_prefix(home).expect("its name");
    let url = format!("~/{}", name.display());
    let options = PushOptions::default();
    scene
        .local
        .git(["config", "--unset-all", "remote.origin.pushurl"]);
    scene.local.git(["config", "remote.origin.pushurl", &url]);
    let session = Session {
        environment: environment([("HOME", home.display().to_string())]),
        ..session()
    };
    let attempts = push(
        &open(&scene.local),
        &origin(),
        &[spec(MAIN, MAIN)],
        &options,
        &session,
    );
    let [attempt] = attempts.expect("push").try_into().expect("one URL");
    attempt.outcome.expect("the remote is there");
    let tip = scene.local.git(["rev-parse", "HEAD"]);
    assert_eq!(refs(remote), format!("{MAIN} {tip}"));
}
