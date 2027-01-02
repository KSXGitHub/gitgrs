//! What a repository on this machine refuses, and why.

use super::{MAIN, Pair, deletion, forced, spec, statuses};
use crate::support::{
    Hooks, bare, follower, object_id, open, origin, push, ref_name, refs, session,
};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{
    FetchOptions, PushOptions, PushReport, PushSource, PushSpec, PushStatus, Rejection, fetch,
};
use pretty_assertions::assert_eq;
use std::{fs, sync::Arc};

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

/// Whether git as the remote refuses what git pushes to it. Its reasons are not
/// compared, because each version words them in its own way.
fn is_refused_by_git(pair: &Pair, refspec: &str) -> bool {
    let arguments = ["push", "--quiet", "origin", refspec];
    let output = pair.local.try_git_in(pair.local.path(), arguments);
    !output.status.success()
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
    assert!(is_refused_by_git(&pair, &refspec));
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

/// Push to the branch `topic`, which is checked out, and check that git treats the
/// push the same way.
fn compare_with_git(
    (pair, _worktrees): (Pair, Fixture),
    spec: PushSpec,
    refspec: &str,
) -> PushStatus {
    let is_refused = is_refused_by_git(&pair, refspec);
    pair.remote.git(["update-ref", TOPIC, "main"]);
    let status = statuses(&pair.push(&[spec])).remove(0);
    assert_eq!(status != PushStatus::Updated, is_refused, "{status:?}");
    status
}

#[test]
fn a_branch_that_is_checked_out_is_refused_as_git_refuses_it() {
    let checked_out = refused("branch is currently checked out");
    let current = refused("deletion of the current branch prohibited");
    let allowed = PushStatus::Updated;
    for (setting, deleted, moved) in [
        ("denyCurrentBranch=refuse", &checked_out, &checked_out),
        ("denyCurrentBranch=ignore", &current, &allowed),
        ("denyDeletes=true", &checked_out, &checked_out),
        ("denyDeleteCurrent=ignore", &checked_out, &checked_out),
    ] {
        for is_linked in [false, true] {
            let (key, value) = setting.split_once('=').expect("a setting");
            for (spec, refspec, status) in [
                (deletion(TOPIC), ":topic", deleted),
                (spec(MAIN, TOPIC), "main:topic", moved),
            ] {
                let scene = with_checked_out_branch(is_linked);
                let key = format!("receive.{key}");
                scene.0.remote.git(["config", &key, value]);
                let ours = compare_with_git(scene, spec, refspec);
                assert_eq!(ours, *status, "{setting} {is_linked}");
            }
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
        for refspec in [format!("+{id}:{MAIN}"), format!("{id}:{TOPIC}")] {
            assert!(is_refused_by_git(&pair, &refspec), "{refspec}");
        }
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

/// `topic` of the remote is in the file of the packed refs, where it is no obstacle to the
/// file system.
fn with_packed_topic() -> Pair {
    let pair = Pair::published();
    pair.remote.git(["branch", "topic", "main"]);
    pair.remote.git(["pack-refs", "--all"]);
    pair
}

#[test]
fn a_branch_below_one_that_is_packed_is_refused() {
    let below = "refs/heads/topic/one";
    for options in [PushOptions::default(), atomic()] {
        let pair = with_packed_topic();
        assert!(is_refused_by_git(&pair, "main:refs/heads/topic/one"));
        let report = pair.push_with(&[spec(MAIN, below)], &options);
        let reason = format!("failed to update ref: {below} cannot exist next to {TOPIC}");
        assert_eq!(statuses(&report), [refused(&reason)]);
        assert_eq!(
            refs(&pair.remote).lines().count(),
            2,
            "nothing was written: {}",
            refs(&pair.remote),
        );
    }
}

#[test]
fn a_branch_can_take_the_place_of_one_that_is_deleted_before() {
    let pair = with_packed_topic();
    let specs = [deletion(TOPIC), spec(MAIN, "refs/heads/topic/one")];
    let report = pair.push(&specs);
    assert_eq!(
        statuses(&report),
        [PushStatus::Updated, PushStatus::Updated],
    );
    assert_eq!(pair.remote_tip("topic/one"), pair.local_tip("main"));
}

/// The push has succeeded, and the next fetch with pruning makes room for the ref.
#[test]
fn a_remote_tracking_branch_is_left_out_if_another_one_is_in_its_place() {
    let pair = with_packed_topic();
    pair.local.git(["fetch", "--quiet"]);
    pair.local.git(["pack-refs", "--all"]);
    pair.remote.git(["branch", "--quiet", "-D", "topic"]);
    let report = pair.push(&[spec(MAIN, "refs/heads/topic/one")]);
    assert_eq!(statuses(&report), [PushStatus::Updated]);
    assert_eq!(
        report.messages,
        "error: cannot move refs/remotes/origin/topic/one: refs/remotes/origin/topic/one cannot \
         exist next to refs/remotes/origin/topic\n",
    );
}
