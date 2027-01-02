//! Branches whose names exclude each other.

use super::{Pair, changes};
use crate::support::{ref_name, refs};
use gitgrs_fixture::Fixture;
use gitgrs_remote::{FetchOptions, FetchRejection, RefUpdateKind, TagPolicy};
use pretty_assertions::assert_eq;
use std::fs;

const TOPIC: &str = "refs/remotes/origin/topic";
const BELOW: &str = "refs/remotes/origin/topic/one";

const PRUNE: FetchOptions = FetchOptions {
    tags: TagPolicy::Automatic,
    prune: true,
};

/// Two clones in which `origin/topic` is packed and has no log, as git makes them, of a
/// repository that has `topic/one` in the place of `topic` by now.
fn with_packed_topic() -> (Fixture, Pair) {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["branch", "topic"]);
    let pair = Pair::of(&source);
    pair.git(&["pack-refs", "--all"]);
    for fixture in [&pair.ours, &pair.theirs] {
        let log = fixture.join(format!(".git/logs/{TOPIC}"));
        fs::remove_file(log).expect("a fetch writes a log");
    }
    source.git(["branch", "--quiet", "-D", "topic"]);
    source.git(["branch", "topic/one"]);
    (source, pair)
}

fn replaced() -> [(String, RefUpdateKind); 2] {
    [
        (TOPIC.to_owned(), RefUpdateKind::Deleted),
        (BELOW.to_owned(), RefUpdateKind::New),
    ]
}

#[test]
fn a_branch_is_left_out_while_another_one_is_in_its_place() {
    let (source, pair) = with_packed_topic();
    source.commit_file("file", "2", "two");
    let rejection = RefUpdateKind::Rejected(FetchRejection::InTheWay(ref_name(TOPIC)));
    let report = pair.fetch(FetchOptions::default(), &[]);
    assert_eq!(
        changes(&report),
        [
            (BELOW.to_owned(), rejection),
            (
                "refs/remotes/origin/main".to_owned(),
                RefUpdateKind::FastForward,
            ),
        ],
    );
    // git leaves an empty directory where it could not write the ref.
    for fixture in [&pair.ours, &pair.theirs] {
        for place in ["", "logs/"] {
            let place = fixture.join(format!(".git/{place}{TOPIC}"));
            fs::create_dir_all(place).expect("make a directory");
        }
    }
    assert_eq!(changes(&pair.fetch(PRUNE, &["--prune"])), replaced());
}

/// Versions of this program before this was noticed left both refs behind.
#[test]
fn pruning_mends_a_repository_in_which_both_refs_are() {
    let (_source, pair) = with_packed_topic();
    for fixture in [&pair.ours, &pair.theirs] {
        let commit = fixture.git(["rev-parse", TOPIC]);
        let null = "0".repeat(commit.len());
        fixture.write(format!(".git/{BELOW}"), format!("{commit}\n"));
        let entry = format!("{null} {commit} Ada <ada@example.com> 0 +0000\tfetch\n");
        fixture.write(format!(".git/logs/{BELOW}"), entry);
        assert!(refs(fixture).contains(TOPIC) && refs(fixture).contains(BELOW));
    }
    assert_eq!(changes(&pair.fetch(PRUNE, &["--prune"])), replaced());
    assert_eq!(pair.fetch(PRUNE, &["--prune"]).updates, []);
}

#[test]
fn branches_that_exclude_each_other_are_pruned_together() {
    let (source, pair) = with_packed_topic();
    for fixture in [&pair.ours, &pair.theirs] {
        let commit = fixture.git(["rev-parse", TOPIC]);
        fixture.write(format!(".git/{BELOW}"), format!("{commit}\n"));
    }
    source.git(["branch", "--quiet", "-D", "topic/one"]);
    let deleted = [TOPIC, BELOW].map(|name| (name.to_owned(), RefUpdateKind::Deleted));
    assert_eq!(changes(&pair.fetch(PRUNE, &["--prune"])), deleted);
}

/// Nobody asked for the tag.
#[test]
fn a_tag_that_another_one_excludes_is_left_out_without_a_word() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    let pair = Pair::of(&source);
    pair.git(&["tag", "v1", "origin/main"]);
    pair.git(&["pack-refs", "--all"]);
    source.git(["tag", "v1/beta"]);
    assert_eq!(pair.fetch(FetchOptions::default(), &[]).updates, []);
    let options = FetchOptions {
        tags: TagPolicy::All,
        ..FetchOptions::default()
    };
    let in_the_way = FetchRejection::InTheWay(ref_name("refs/tags/v1"));
    let rejected = RefUpdateKind::Rejected(in_the_way);
    assert_eq!(
        changes(&pair.fetch(options, &["--tags"])),
        [("refs/tags/v1/beta".to_owned(), rejected)],
    );
}
