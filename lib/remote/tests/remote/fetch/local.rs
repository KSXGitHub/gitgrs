//! What a repository on the same machine sends.

use super::{fetch_into, url};
use crate::support::follower;
use gitgrs_fixture::Fixture;
use gitgrs_remote::FetchOptions;
use pretty_assertions::assert_eq;

/// What `git count-objects` says of the packs.
#[derive(Debug, Eq, PartialEq)]
struct Packs {
    count: usize,
    objects: usize,
    /// In units of 1024 bytes.
    size: usize,
}

impl Packs {
    fn of(fixture: &Fixture) -> Self {
        let report = fixture.git(["count-objects", "-v"]);
        let number = |name: &str| {
            let mut values = report.lines().filter_map(|line| line.strip_prefix(name));
            let value = values.next().expect("a line with this name");
            value.parse::<usize>().expect("a number")
        };
        Self {
            count: number("packs: "),
            objects: number("in-pack: "),
            size: number("size-pack: "),
        }
    }
}

#[test]
fn only_what_is_new_is_sent() {
    let source = Fixture::new();
    for number in 0..20 {
        source.commit_file("file", number.to_string(), "before");
    }
    let follower = follower(&url(&source));
    fetch_into(&follower, FetchOptions::default());
    let before = Packs::of(&follower);
    assert_eq!((before.count, before.objects), (1, 60));
    source.commit_file("file", "new", "after");
    fetch_into(&follower, FetchOptions::default());
    let after = Packs::of(&follower);
    assert_eq!((after.count, after.objects), (2, 63));
}

/// A tag that does not come along takes another connection.
#[test]
fn a_tag_comes_in_the_pack_with_its_commit() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["tag", "-a", "-m", "First", "v1"]);
    let follower = follower(&url(&source));
    fetch_into(&follower, FetchOptions::default());
    let packs = Packs::of(&follower);
    assert_eq!((packs.count, packs.objects), (1, 4));
    assert_eq!(follower.git(["tag"]), "v1");
}

#[test]
fn a_pack_is_compressed_as_the_configuration_of_its_repository_says() {
    let source = Fixture::new();
    source.commit_file("file", "same ".repeat(100_000), "one");
    let size_at = |level: &str| {
        source.git(["config", "pack.compression", level]);
        let follower = follower(&url(&source));
        fetch_into(&follower, FetchOptions::default());
        Packs::of(&follower).size
    };
    let (stored, compressed) = (size_at("0"), size_at("9"));
    assert!(stored > 400 && compressed < 20, "{stored} {compressed}");
}
