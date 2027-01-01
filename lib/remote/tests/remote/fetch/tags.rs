//! Which tags come along.

use super::{Pair, url};
use crate::support::follower;
use gitgrs_fixture::Fixture;
use gitgrs_remote::{FetchOptions, TagPolicy};
use gix::bstr::ByteSlice;
use pretty_assertions::assert_eq;

const ALL_BRANCHES: &str = "+refs/heads/*:refs/remotes/origin/*";
const ONLY_MAIN: &str = "refs/heads/main";
const TO_NOTHING: &str = "refs/heads/main:";
const NOT_SIDE: &str = "^refs/heads/side";
const SIDE: &str = "refs/heads/side:refs/remotes/origin/side";
const MATCHES_NOTHING: &str = "refs/absent/*:refs/absent/*";

/// A repository with two tags on its branches and one beside them.
fn tagged_source() -> Fixture {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["tag", "-a", "-m", "on the branch", "annotated"]);
    source.git(["tag", "light"]);
    source.git(["branch", "side"]);
    source.git(["checkout", "-q", "--detach"]);
    source.commit_file("file", "2", "two");
    source.git(["tag", "-a", "-m", "beside it", "unreachable"]);
    source.git(["checkout", "-q", "main"]);
    source
}

/// Fetch into new repositories with this configuration, and compare them.
fn fetched_tags(
    source: &Fixture,
    refspecs: &[&str],
    tag_option: Option<&str>,
    (policy, arguments): (TagPolicy, &[&str]),
) -> String {
    let pair = Pair {
        ours: follower(&url(source)),
        theirs: follower(&url(source)),
    };
    pair.git(&["config", "--unset-all", "remote.origin.fetch"]);
    for refspec in refspecs {
        pair.git(&["config", "--add", "remote.origin.fetch", refspec]);
    }
    if let Some(option) = tag_option {
        pair.git(&["config", "--", "remote.origin.tagOpt", option]);
    }
    let options = FetchOptions {
        tags: policy,
        ..FetchOptions::default()
    };
    pair.fetch(options, arguments);
    assert_eq!(
        pair.ours.read(".git/FETCH_HEAD").to_str_lossy(),
        pair.theirs.read(".git/FETCH_HEAD").to_str_lossy(),
        "{refspecs:?} {tag_option:?} {policy:?}",
    );
    pair.ours.git(["tag", "--list"])
}

#[test]
fn tags_are_followed_only_if_a_refspec_has_a_destination() {
    let source = tagged_source();
    let none = "";
    let followed = "annotated\nlight";
    let all = "annotated\nlight\nunreachable";
    for (refspecs, automatic) in [
        (vec![], none),
        (vec![ONLY_MAIN], none),
        (vec![TO_NOTHING], none),
        (vec![ONLY_MAIN, NOT_SIDE], none),
        (vec![ALL_BRANCHES], followed),
        (vec![ONLY_MAIN, SIDE], followed),
        (vec![SIDE, ONLY_MAIN], followed),
        (vec![ONLY_MAIN, MATCHES_NOTHING], followed),
    ] {
        for (tag_option, configured) in [
            (None, automatic),
            (Some("--tags"), all),
            (Some("--no-tags"), none),
        ] {
            for (policy, arguments, expected) in [
                (TagPolicy::Automatic, [].as_slice(), configured),
                (TagPolicy::All, &["--tags"], all),
                (TagPolicy::None, &["--no-tags"], none),
            ] {
                assert_eq!(
                    fetched_tags(&source, &refspecs, tag_option, (policy, arguments)),
                    expected,
                    "{refspecs:?} {tag_option:?} {policy:?}",
                );
            }
        }
    }
}
