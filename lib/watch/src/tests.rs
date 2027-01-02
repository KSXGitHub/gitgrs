use crate::{Change, Watch, report};
use crossbeam_channel::{Receiver, unbounded};
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_worker::Waker;
use std::{path::Path, time::Duration};

const LONG: Duration = Duration::from_secs(10);

fn watch(path: &Path) -> (Watch, Receiver<()>) {
    let location = Repository::open(path).unwrap().location();
    let (sender, woken) = unbounded();
    let waker = Waker::new(move || sender.send(()).unwrap_or_default());
    (Watch::start(location, waker).unwrap(), woken)
}

fn next_change((watch, woken): &(Watch, Receiver<()>)) -> Change {
    woken.recv_timeout(LONG).unwrap();
    watch.poll()
}

#[test]
fn a_commit_changes_the_index_and_the_refs() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let watched = watch(fixture.path());
    fixture.commit_file("file", "2", "Go on");
    let mut change = Change::default();
    while change != Change::EVERYTHING {
        change = change.and(next_change(&watched));
    }
}

#[test]
fn changes_that_follow_each_other_are_reported_as_one() {
    let (sender, events) = unbounded();
    let (reports, changes) = unbounded();
    let refs = Change {
        refs: true,
        ..Change::default()
    };
    let index = Change {
        index: true,
        ..Change::default()
    };
    for change in [Change::default(), refs, index, refs] {
        sender.send(change).unwrap();
    }
    drop(sender);
    report(&events, &reports, &Waker::new(|| {}));
    assert_eq!(changes.try_iter().collect::<Vec<_>>(), [Change::EVERYTHING]);
}

#[test]
fn a_branch_in_a_new_directory_is_noticed() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let watched = watch(fixture.path());
    fixture.git(["branch", "some/new/branch"]);
    assert!(next_change(&watched).refs);
    fixture.git(["commit", "-q", "--allow-empty", "-m", "Go on"]);
    next_change(&watched);
    fixture.git(["update-ref", "refs/heads/some/new/branch", "HEAD"]);
    assert!(next_change(&watched).refs);
}

#[test]
fn packing_the_refs_is_noticed() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    fixture.git(["pack-refs", "--all"]);
    fixture.git(["branch", "other"]);
    let watched = watch(fixture.path());
    fixture.git(["pack-refs", "--all"]);
    assert!(next_change(&watched).refs);
}

#[test]
fn a_linked_worktree_sees_the_branches_of_the_repository() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    fixture.git(["worktree", "add", "-q", "-b", "side", "linked"]);
    let watched = watch(&fixture.join("linked"));
    fixture.git(["branch", "another"]);
    assert!(next_change(&watched).refs);
}

#[test]
fn the_thread_ends_with_the_watch() {
    let fixture = Fixture::new();
    let (watch, woken) = watch(fixture.path());
    drop(watch);
    let closed = woken.recv_timeout(LONG).unwrap_err();
    assert!(closed.is_disconnected());
}
