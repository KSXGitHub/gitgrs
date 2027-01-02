mod abilities;
mod failure;
mod refusal;
mod urls;

use crate::support::{
    Hooks, bare, follower, object_id, open, origin, push, ref_name, refs, session,
};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    PushOptions, PushReport, PushSource, PushSpec, PushStatus, Rejection, RemoteError,
};
use pretty_assertions::assert_eq;
use std::{
    fs,
    io::{Write, stderr},
    os::unix::fs::chown,
    sync::Arc,
};

/// A repository with one commit, and the empty one that it pushes to.
struct Pair {
    local: Fixture,
    remote: Fixture,
}

impl Pair {
    fn new() -> Self {
        let remote = bare();
        let local = follower(remote.path().to_str().expect("a temporary path"));
        local.commit_file("dir/file", "1", "one");
        Self { local, remote }
    }

    /// A pair whose remote has the branch `main` already.
    fn published() -> Self {
        let pair = Self::new();
        pair.local.git(["push", "--quiet", "origin", "main"]);
        pair
    }

    fn push(&self, specs: &[PushSpec]) -> PushReport {
        self.push_with(specs, &PushOptions::default())
    }

    fn push_with(&self, specs: &[PushSpec], options: &PushOptions) -> PushReport {
        let report = push(&open(&self.local), &origin(), specs, options, &session());
        self.remote.git(["fsck", "--strict"]);
        report.expect("push")
    }

    fn remote_tip(&self, name: &str) -> String {
        self.remote.git(["rev-parse", name])
    }

    fn local_tip(&self, name: &str) -> String {
        self.local.git(["rev-parse", name])
    }
}

fn spec(source: &str, destination: &str) -> PushSpec {
    PushSpec {
        source: Some(PushSource::Ref(ref_name(source))),
        destination: ref_name(destination),
        force: false,
        expected: None,
    }
}

fn forced(source: &str, destination: &str) -> PushSpec {
    PushSpec {
        force: true,
        ..spec(source, destination)
    }
}

fn deletion(destination: &str) -> PushSpec {
    PushSpec {
        source: None,
        destination: ref_name(destination),
        force: false,
        expected: None,
    }
}

const MAIN: &str = "refs/heads/main";

fn statuses(report: &PushReport) -> Vec<PushStatus> {
    report
        .refs
        .iter()
        .map(|pushed| pushed.status.clone())
        .collect()
}

#[test]
fn a_new_branch_arrives_and_is_followed() {
    let pair = Pair::new();
    let report = pair.push(&[spec(MAIN, MAIN)]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
    assert_eq!(pair.remote_tip("main"), pair.local_tip("main"));
    assert_eq!(pair.local_tip("origin/main"), pair.local_tip("main"));
    assert_eq!(
        pair.local
            .git(["reflog", "-1", "--format=%gs", "refs/remotes/origin/main"]),
        "update by push",
    );
}

#[test]
fn only_what_the_remote_lacks_is_sent() {
    let pair = Pair::published();
    pair.local.commit_file("dir/other", "2", "two");
    let count = || {
        let counted = pair.remote.git(["count-objects", "-v"]);
        let count = |key: &str| {
            counted
                .lines()
                .find_map(|line| line.strip_prefix(key)?.trim().parse::<usize>().ok())
                .expect("git counts objects")
        };
        count("count:") + count("in-pack:")
    };
    let before = count();
    let report = pair.push(&[spec(MAIN, MAIN)]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
    // A commit, two trees and a blob.
    assert_eq!(count() - before, 4);
}

#[test]
fn commits_with_odd_signatures_are_pushed_as_they_are() {
    let pair = Pair::published();
    pair.remote.git(["config", "fsck.badEmail", "ignore"]);
    let odd = "A B <a@b 1700000000 +0700";
    for message in ["two", "three"] {
        for _ in 0..2 {
            pair.local.commit(message);
            pair.local.sign(odd, odd);
        }
        let report = pair.push(&[spec(MAIN, MAIN)]);
        assert_eq!(statuses(&report), [PushStatus::Updated]);
        assert_eq!(pair.remote_tip("main"), pair.local_tip("main"));
    }
}

#[test]
fn what_is_there_already_is_up_to_date() {
    let pair = Pair::published();
    pair.local
        .git(["update-ref", "-d", "refs/remotes/origin/main"]);
    let report = pair.push(&[spec(MAIN, MAIN)]);
    assert_eq!(statuses(&report), [PushStatus::UpToDate]);
    assert_eq!(pair.local_tip("origin/main"), pair.local_tip("main"));
}

#[test]
fn a_rewritten_branch_needs_force() {
    let pair = Pair::published();
    let old = pair.local_tip("main");
    pair.local.git(["commit", "-q", "--amend", "-m", "another"]);
    let report = pair.push(&[spec(MAIN, MAIN)]);
    assert_eq!(
        statuses(&report),
        [PushStatus::Rejected(Rejection::NonFastForward)],
    );
    assert_eq!(pair.remote_tip("main"), old);
    assert_eq!(pair.local_tip("origin/main"), old);
    let report = pair.push(&[forced(MAIN, MAIN)]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
    assert_eq!(pair.remote_tip("main"), pair.local_tip("main"));
}

#[test]
fn a_branch_that_others_pushed_to_has_to_be_fetched_first() {
    let pair = Pair::published();
    let other = follower(pair.remote.path().to_str().expect("a temporary path"));
    other.git(["pull", "--quiet", "origin", "main"]);
    other.commit_file("file", "theirs", "theirs");
    other.git(["push", "--quiet", "origin", "main"]);
    pair.local.commit_file("file", "ours", "ours");
    let report = pair.push(&[spec(MAIN, MAIN)]);
    assert_eq!(
        statuses(&report),
        [PushStatus::Rejected(Rejection::FetchFirst)],
    );
}

#[test]
fn an_expected_value_protects_what_others_pushed() {
    let pair = Pair::published();
    let old = pair.local_tip("main");
    pair.local.git(["commit", "-q", "--amend", "-m", "another"]);
    let expecting = |id: &str| PushSpec {
        expected: Some(object_id(id)),
        ..forced(MAIN, MAIN)
    };
    let report = pair.push(&[expecting(&pair.local_tip("main"))]);
    assert_eq!(statuses(&report), [PushStatus::Rejected(Rejection::Stale)]);
    assert_eq!(pair.remote_tip("main"), old);
    let report = pair.push(&[expecting(&old)]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
}

#[test]
fn all_zeros_expect_that_there_is_no_ref() {
    let pair = Pair::published();
    let new = |destination| PushSpec {
        expected: Some(object_id(&"0".repeat(40))),
        ..spec(MAIN, destination)
    };
    let report = pair.push(&[new("refs/heads/topic")]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
    pair.local.commit_file("file", "2", "two");
    let report = pair.push(&[new("refs/heads/topic")]);
    assert_eq!(statuses(&report), [PushStatus::Rejected(Rejection::Stale)]);
}

#[test]
fn a_ref_without_a_source_is_deleted() {
    let pair = Pair::published();
    let topic = "refs/heads/topic";
    pair.push(&[spec(MAIN, topic)]);
    assert_eq!(pair.local_tip("origin/topic"), pair.local_tip("main"));
    let report = pair.push(&[deletion(topic), deletion("refs/heads/none")]);
    assert_eq!(
        statuses(&report),
        [
            PushStatus::Updated,
            PushStatus::Rejected(Rejection::NotFound)
        ],
    );
    let main = pair.local_tip("main");
    assert_eq!(refs(&pair.remote), format!("{MAIN} {main}"));
    assert!(!refs(&pair.local).contains("origin/topic"));
}

#[test]
fn an_annotated_tag_arrives_as_an_object_and_does_not_move_by_itself() {
    let pair = Pair::published();
    pair.local.git(["tag", "-a", "-m", "annotated", "v1"]);
    let tag = "refs/tags/v1";
    let report = pair.push(&[spec(tag, tag)]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
    assert_eq!(pair.remote.git(["cat-file", "-t", tag]), "tag");
    pair.local.git(["tag", "-f", "-a", "-m", "moved", "v1"]);
    let report = pair.push(&[spec(tag, tag)]);
    assert_eq!(
        statuses(&report),
        [PushStatus::Rejected(Rejection::TagExists)],
    );
    let report = pair.push(&[forced(tag, tag)]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
    assert_eq!(pair.remote_tip(tag), pair.local_tip(tag));
}

#[test]
fn a_commit_that_no_ref_points_at_can_become_a_branch() {
    let pair = Pair::published();
    let first = pair.local_tip("main");
    pair.local.commit_file("file", "2", "two");
    let middle = pair.local_tip("main");
    pair.local.commit_file("file", "3", "three");
    let report = pair.push(&[PushSpec {
        source: Some(PushSource::Object(object_id(&middle))),
        ..spec(MAIN, "refs/heads/topic")
    }]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
    assert_eq!(pair.remote_tip("topic"), middle);
    assert_eq!(pair.remote_tip("main"), first);
}

#[test]
fn an_atomic_push_updates_everything_or_nothing() {
    let pair = Pair::published();
    let before = refs(&pair.remote);
    pair.local.git(["commit", "-q", "--amend", "-m", "another"]);
    let options = PushOptions {
        atomic: true,
        ..PushOptions::default()
    };
    let specs = [spec(MAIN, MAIN), spec(MAIN, "refs/heads/topic")];
    let report = pair.push_with(&specs, &options);
    assert_eq!(
        statuses(&report),
        [
            PushStatus::Rejected(Rejection::NonFastForward),
            PushStatus::Rejected(Rejection::Atomic),
        ],
    );
    assert_eq!(refs(&pair.remote), before);
    let report = pair.push(&specs);
    assert_eq!(
        statuses(&report),
        [
            PushStatus::Rejected(Rejection::NonFastForward),
            PushStatus::Updated
        ],
    );
}

#[test]
fn a_checked_out_branch_is_refused_unless_the_remote_allows_it() {
    let remote = Fixture::new();
    remote.commit_file("file", "theirs", "theirs");
    let local = follower(remote.path().to_str().expect("a temporary path"));
    local.git(["pull", "--quiet", "origin", "main"]);
    local.commit_file("file", "ours", "ours");
    let pair = Pair { local, remote };
    let report = pair.push(&[spec(MAIN, MAIN), spec(MAIN, "refs/heads/topic")]);
    assert_eq!(
        statuses(&report),
        [
            PushStatus::Rejected(Rejection::Remote(
                "branch is currently checked out".to_owned()
            )),
            PushStatus::Updated,
        ],
    );
    pair.remote
        .git(["config", "receive.denyCurrentBranch", "ignore"]);
    let report = pair.push(&[spec(MAIN, MAIN)]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
}

#[test]
fn the_remote_can_deny_what_loses_commits() {
    let pair = Pair::published();
    pair.push(&[spec(MAIN, "refs/heads/topic")]);
    pair.remote.git(["config", "receive.denyDeletes", "true"]);
    pair.remote
        .git(["config", "receive.denyNonFastForwards", "true"]);
    pair.local.git(["commit", "-q", "--amend", "-m", "another"]);
    let refused = |reason: &str| PushStatus::Rejected(Rejection::Remote(reason.to_owned()));
    let report = pair.push(&[forced(MAIN, MAIN), deletion("refs/heads/topic")]);
    assert_eq!(
        statuses(&report),
        [refused("non-fast-forward"), refused("deletion prohibited")],
    );
    pair.remote.git(["config", "receive.denyDeletes", "false"]);
    let report = pair.push(&[deletion(MAIN)]);
    assert_eq!(
        statuses(&report),
        [refused("deletion of the current branch prohibited")],
    );
}

#[test]
fn the_remote_protects_nothing_but_branches() {
    let pair = Pair::published();
    for setting in ["receive.denyDeletes", "receive.denyNonFastForwards"] {
        pair.remote.git(["config", setting, "true"]);
    }
    let names = ["refs/tags/one", "refs/notes/one"];
    pair.push(&names.map(|name| spec(MAIN, name)));
    pair.local.git(["commit", "-q", "--amend", "-m", "another"]);
    let report = pair.push(&names.map(|name| forced(MAIN, name)));
    assert_eq!(statuses(&report), [const { PushStatus::Updated }; 2]);
    let report = pair.push(&names.map(deletion));
    assert_eq!(statuses(&report), [const { PushStatus::Updated }; 2]);
}

#[test]
fn the_hooks_of_a_local_remote_decide_and_their_output_is_reported() {
    let pair = Pair::new();
    let hooks = pair.remote.join("hooks");
    let options = PushOptions {
        hooks: Some(Arc::new(Hooks)),
        ..PushOptions::default()
    };
    let specs = [spec(MAIN, MAIN), spec(MAIN, "refs/heads/topic")];
    Hooks::install(
        &hooks,
        "update",
        r#"echo "no $1"; test "$1" != refs/heads/main"#,
    );
    let report = pair.push_with(&specs, &options);
    assert_eq!(
        statuses(&report),
        [
            PushStatus::Rejected(Rejection::Remote("hook declined".to_owned())),
            PushStatus::Updated,
        ],
    );
    assert_eq!(report.messages, "no refs/heads/main\nno refs/heads/topic\n");
    let main = pair.local_tip("main");
    Hooks::install(&hooks, "pre-receive", "cat; exit 1");
    let report = pair.push_with(&[spec(MAIN, "refs/heads/third")], &options);
    assert_eq!(
        statuses(&report),
        [PushStatus::Rejected(Rejection::Remote(
            "pre-receive hook declined".to_owned()
        ))],
    );
    assert_eq!(
        report.messages,
        format!("{} {main} refs/heads/third\n", "0".repeat(40)),
    );
}

/// Its hooks would run with the rights of the user who pushes.
#[test]
fn a_repository_of_another_user_is_not_pushed_to() {
    let pair = Pair::new();
    let git_dir = fs::canonicalize(pair.remote.path()).expect("it exists");
    if let Err(error) = chown(&git_dir, Some(4321), None) {
        // The test harness hides what `eprintln!` writes, and not this.
        let _ = writeln!(
            stderr(),
            "no owner was changed, so nothing was checked: {error}",
        );
        return;
    }
    let specs = [spec("refs/heads/main", "refs/heads/main")];
    let options = PushOptions::default();
    let outcome = push(&open(&pair.local), &origin(), &specs, &options, &session());
    assert!(
        matches!(outcome, Err(RemoteError::ForeignRepository { .. })),
        "{outcome:?}",
    );
}

#[test]
fn the_pre_push_hook_sees_the_commands_and_can_stop_them() {
    let pair = Pair::published();
    let old = pair.local_tip("main");
    let new = pair.local.commit_file("file", "2", "two");
    pair.push(&[spec("refs/remotes/origin/main", "refs/heads/gone")]);
    let options = PushOptions {
        hooks: Some(Arc::new(Hooks)),
        ..PushOptions::default()
    };
    Hooks::install(
        &pair.local.join(".git/hooks"),
        "pre-push",
        r#"echo "$1 $2"; cat; exit 1"#,
    );
    let error = push(
        &open(&pair.local),
        &origin(),
        &[
            spec(MAIN, MAIN),
            deletion("refs/heads/gone"),
            spec("refs/remotes/origin/main", "refs/heads/gone"),
        ],
        &options,
        &session(),
    )
    .expect_err("the hook refuses");
    let RemoteError::HookRefused { output } = error else {
        panic!("another error: {error}");
    };
    let zeros = "0".repeat(40);
    assert_eq!(
        output,
        format!(
            "origin {}\n{MAIN} {new} {MAIN} {old}\n(delete) {zeros} refs/heads/gone {old}\n",
            pair.remote.path().display(),
        ),
    );
    assert_eq!(pair.remote_tip("main"), old);
}

#[test]
fn the_url_for_pushing_may_be_another_one() {
    let pair = Pair::new();
    pair.local.git(["remote", "set-url", "origin", "mirror:a"]);
    let target = pair.remote.path().display().to_string();
    pair.local
        .git(["config", &format!("url.{target}.pushInsteadOf"), "mirror:a"]);
    pair.push(&[spec(MAIN, MAIN)]);
    assert_eq!(pair.remote_tip("main"), pair.local_tip("main"));
    pair.local.git([
        "config",
        "--unset-all",
        &format!("url.{target}.pushInsteadOf"),
    ]);
    pair.local.git(["config", "remote.origin.pushurl", &target]);
    let report = pair.push(&[spec(MAIN, MAIN)]);
    assert_eq!(statuses(&report), [PushStatus::UpToDate]);
}
