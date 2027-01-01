//! What a repository on this machine refuses, and why.

use super::{MAIN, Pair, deletion, forced, spec, statuses};
use crate::support::{
    Hooks, bare, follower, object_id, open, origin, program, push, ref_name, refs, session,
};
use command_extra::CommandExtra;
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    FetchOptions, HookCall, HookOutcome, HookRunner, PushOptions, PushReport, PushSource, PushSpec,
    PushStatus, Rejection, fetch,
};
use pretty_assertions::assert_eq;
use std::{
    fs,
    io::{self, ErrorKind},
    sync::Arc,
};

const TOPIC: &str = "refs/heads/topic";

fn refused(reason: &str) -> PushStatus {
    PushStatus::Rejected(Rejection::Remote(reason.to_owned()))
}

fn atomic() -> PushOptions {
    PushOptions {
        atomic: true,
        hooks: Some(Arc::new(Hooks)),
    }
}

#[test]
fn an_atomic_push_updates_nothing_if_the_remote_refuses_a_part() {
    let pair = Pair::new();
    let script = "test $1 != refs/heads/topic";
    Hooks::install(&pair.remote.join("hooks"), "update", script);
    let specs = [spec(MAIN, MAIN), spec(MAIN, TOPIC)];
    let report = pair.push_with(&specs, &atomic());
    assert_eq!(
        statuses(&report),
        [refused("atomic push failure"), refused("hook declined")],
    );
    assert_eq!(refs(&pair.remote), "");
}

/// The reasons of a push to `main/below`, which cannot be there along with `main`,
/// and to another branch.
fn reasons_of_a_conflict(options: &PushOptions) -> (PushReport, Pair) {
    let pair = Pair::published();
    pair.local.commit_file("file", "2", "two");
    let specs = [spec(MAIN, "refs/heads/main/below"), spec(MAIN, TOPIC)];
    (pair.push_with(&specs, options), pair)
}

fn is_conflict(status: &PushStatus) -> bool {
    matches!(
        status,
        PushStatus::Rejected(Rejection::Remote(reason))
            if reason.starts_with("failed to update ref: "),
    )
}

#[test]
fn a_ref_that_cannot_be_written_is_refused_alone() {
    let (report, pair) = reasons_of_a_conflict(&PushOptions::default());
    let statuses = statuses(&report);
    assert!(is_conflict(&statuses[0]), "{statuses:?}");
    assert_eq!(statuses[1], PushStatus::Updated);
    assert_eq!(pair.remote_tip("topic"), pair.local_tip("main"));
}

#[test]
fn a_ref_that_cannot_be_written_fails_an_atomic_push() {
    let (report, pair) = reasons_of_a_conflict(&atomic());
    let statuses = statuses(&report);
    assert!(statuses.iter().all(is_conflict), "{statuses:?}");
    assert_eq!(
        pair.remote.git(["for-each-ref", "--format=%(refname)"]),
        MAIN,
    );
}

/// Hooks that cannot be started.
struct Broken;

impl HookRunner for Broken {
    fn run(&self, _: &HookCall) -> io::Result<HookOutcome> {
        Err(ErrorKind::PermissionDenied.into())
    }
}

#[test]
fn a_push_without_its_hooks_does_not_happen() {
    let pair = Pair::new();
    let options = PushOptions {
        hooks: Some(Arc::new(Broken)),
        ..PushOptions::default()
    };
    let error = push(
        &open(&pair.local),
        &origin(),
        &[spec(MAIN, MAIN)],
        &options,
        &session(),
    )
    .expect_err("the hook did not run");
    assert_eq!(
        error.to_string(),
        "cannot run the pre-push hook: permission denied",
    );
    assert_eq!(refs(&pair.remote), "");
}

/// Why the remote refuses what git pushes to it.
fn refusals_by_git(pair: &Pair, refspecs: &[&str]) -> Vec<String> {
    let output = program("git")
        .with_args(["push", "--porcelain", "origin"])
        .with_args(refspecs)
        .with_current_dir(pair.local.path())
        .output()
        .expect("run git");
    let output = String::from_utf8(output.stdout).expect("plain text");
    let refusals = output.lines().filter_map(|line| line.strip_prefix("!\t"));
    let reasons = refusals.filter_map(|line| line.rsplit_once("[remote rejected] "));
    reasons.map(|(_, reason)| reason.to_owned()).collect()
}

fn refusals(report: &PushReport) -> Vec<String> {
    let reasons = report.rejected().map(|(_, rejection)| match rejection {
        Rejection::Remote(reason) => format!("({reason})"),
        other => panic!("{other:?} was not said by the remote"),
    });
    reasons.collect()
}

#[test]
fn a_branch_that_points_at_no_commit_is_refused_as_git_refuses_it() {
    let pair = Pair::published();
    let tree = pair.local_tip("main^{tree}");
    pair.remote.write(TOPIC, format!("{tree}\n"));
    pair.remote
        .git(["config", "receive.denyNonFastForwards", "true"]);
    let refspec = format!("+{MAIN}:{TOPIC}");
    let report = push(
        &open(&pair.local),
        &origin(),
        &[forced(MAIN, TOPIC)],
        &PushOptions::default(),
        &session(),
    )
    .expect("push");
    assert_eq!(refusals(&report), refusals_by_git(&pair, &[&refspec]));
    assert_eq!(statuses(&report), [refused("bad ref")]);
}

/// A remote that has the branch `topic` checked out, either in a working directory
/// that is linked to a bare repository, or in its own one.
fn with_checked_out_branch(is_linked: bool) -> (Pair, Fixture) {
    let pair = Pair::published();
    let worktrees = Fixture::empty_directory();
    if is_linked {
        let directory = worktrees.join("linked");
        let directory = directory.to_str().expect("a temporary path");
        let arguments = ["worktree", "add", "-q", "-b", "topic", directory, "main"];
        pair.remote.git(arguments);
    } else {
        pair.remote.git(["branch", "topic", "main"]);
        pair.remote.git(["symbolic-ref", "HEAD", TOPIC]);
        pair.remote.git(["config", "core.bare", "false"]);
    }
    pair.local.commit_file("file", "2", "two");
    (pair, worktrees)
}

#[test]
fn a_branch_that_is_checked_out_is_refused_as_git_refuses_it() {
    for is_linked in [false, true] {
        for config in [
            "receive.denyCurrentBranch=refuse",
            "receive.denyCurrentBranch=ignore",
            "receive.denyDeletes=true",
            "receive.denyDeleteCurrent=ignore",
        ] {
            let (pair, _worktrees) = with_checked_out_branch(is_linked);
            let (key, value) = config.split_once('=').expect("a setting");
            pair.remote.git(["config", key, value]);
            let ours = refusals(&pair.push(&[deletion(TOPIC)]));
            if ours.is_empty() {
                pair.remote.git(["update-ref", TOPIC, "main"]);
            }
            assert_eq!(
                ours,
                refusals_by_git(&pair, &[":topic"]),
                "{config} {is_linked}",
            );
            if ours.is_empty() {
                pair.remote.git(["update-ref", TOPIC, "main"]);
            }
            let ours = refusals(&pair.push(&[spec(MAIN, TOPIC)]));
            pair.remote.git(["update-ref", TOPIC, "main"]);
            assert_eq!(
                ours,
                refusals_by_git(&pair, &["main:topic"]),
                "{config} {is_linked}",
            );
        }
    }
}

#[test]
fn a_branch_points_at_a_commit() {
    let pair = Pair::published();
    pair.local.git(["tag", "-a", "-m", "annotated", "v1"]);
    let before = refs(&pair.remote);
    for source in ["main^{tree}", "main:dir/file", "v1"] {
        let id = pair.local_tip(source);
        let spec = |destination, force| PushSpec {
            source: Some(PushSource::Object(object_id(&id))),
            destination: ref_name(destination),
            force,
            expected: None,
        };
        let report = pair.push(&[spec(MAIN, false)]);
        let rejected = PushStatus::Rejected(Rejection::NotACommit);
        assert_eq!(statuses(&report), [rejected], "{source}");
        let report = pair.push(&[spec(MAIN, true), spec(TOPIC, false)]);
        let reason = "failed to update ref: a branch has to point at a commit";
        assert_eq!(
            statuses(&report),
            [refused(reason), refused(reason)],
            "{source}",
        );
        let branches = [format!("+{id}:{MAIN}"), format!("{id}:{TOPIC}")];
        let branches = branches.each_ref().map(String::as_str);
        // Each version of git words it in its own way.
        assert_eq!(refusals_by_git(&pair, &branches).len(), 2, "{source}");
        assert_eq!(refs(&pair.remote), before);
        let report = pair.push(&[spec("refs/tags/other", false)]);
        assert_eq!(statuses(&report), [PushStatus::Updated], "{source}");
        pair.remote.git(["tag", "-d", "other"]);
    }
}

#[test]
fn a_history_that_ends_early_is_not_taken_for_a_whole_one() {
    let source = Pair::published();
    source.local.commit_file("file", "2", "two");
    let url = format!("file://{}", source.local.path().display());
    let shallow = Fixture::empty_directory();
    shallow.git(["clone", "--quiet", "--depth=1", &url, "."]);
    let empty = bare();
    let url = empty.path().to_str().expect("a temporary path");
    shallow.git(["remote", "set-url", "origin", url]);
    let options = PushOptions::default();
    let report = push(
        &open(&shallow),
        &origin(),
        &[spec(MAIN, MAIN)],
        &options,
        &session(),
    );
    let report = report.expect("push");
    assert_eq!(statuses(&report), [refused("missing necessary objects")]);
    assert_eq!(refs(&empty), "");
}

#[test]
fn a_damaged_repository_names_the_object_that_it_lacks() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let missing = source.git(["rev-parse", "main:file"]);
    let (directory, name) = missing.split_at(2);
    let object = source.join(".git/objects").join(directory).join(name);
    fs::remove_file(object).expect("the object is in a file of its own");
    let follower = follower(source.path().to_str().expect("a temporary path"));
    let options = FetchOptions::default();
    let error = fetch(&open(&follower), &origin(), options, &session());
    let error = error.expect_err("an object is missing").to_string();
    let expected = format!("object {missing} cannot be read");
    assert!(error.contains(&expected), "{error}");
    assert_eq!(refs(&follower), "");
}
