//! What the commit of a merge and the log say, here and with git.

use super::{diverged, run};
use crate::{
    Destination, FastForward, MergeSource, merge,
    testing::{open, revision},
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// Look at the merge on top, and take it back.
fn take_back(fixture: &Fixture) -> String {
    let text = fixture.git(["log", "-1", "--format=%B|%gs", "--walk-reflogs"]);
    fixture.git(["reset", "--quiet", "--hard", "HEAD~1"]);
    text
}

/// What the merge of a revision into `destination` by git says.
fn with_git(fixture: &Fixture, name: &str, destination: &str) -> String {
    fixture.git(["switch", "--quiet", destination]);
    fixture.git(["merge", "--quiet", "--no-ff", "--no-edit", name]);
    take_back(fixture)
}

/// Compare the merge of a branch, a tag and the like into what is checked out.
fn compare(fixture: &Fixture, name: &str, source: &str, destination: &str) {
    let expected = with_git(fixture, name, destination);
    run(fixture, source, &Destination::Head, FastForward::Never).unwrap();
    assert_eq!(take_back(fixture), expected, "{name} into {destination}");
}

#[test]
fn every_kind_of_source_is_named_as_git_names_it() {
    let fixture = diverged();
    fixture.git(["tag", "light", "theirs"]);
    let message = "--message=Subject\n\nBody\n";
    fixture.git(["tag", "--annotate", message, "annotated", "theirs"]);
    fixture.git(["update-ref", "refs/remotes/origin/r", "theirs"]);
    fixture.git(["update-ref", "refs/changes/1", "theirs"]);
    for (name, source) in [
        ("theirs", "refs/heads/theirs"),
        ("light", "refs/tags/light"),
        ("annotated", "refs/tags/annotated"),
        ("origin/r", "refs/remotes/origin/r"),
        ("refs/changes/1", "refs/changes/1"),
    ] {
        compare(&fixture, name, source, "other");
    }
    let id = revision(&fixture, "theirs");
    let expected = with_git(&fixture, &id.to_string(), "other");
    let cancel = Cancel::default();
    let (source, head) = (MergeSource::Commit(id), Destination::Head);
    merge(&open(&fixture), &source, &head, FastForward::Never, &cancel).unwrap();
    assert_eq!(take_back(&fixture), expected);
}

/// The configuration has patterns for branches that everything is merged into, and an
/// empty one takes back those before it.
#[test]
fn a_destination_is_named_unless_it_is_a_main_branch() {
    let fixture = diverged();
    fixture.git(["branch", "master", "main"]);
    for pattern in [None, Some("oth*"), Some(""), Some("m*")] {
        if let Some(pattern) = pattern {
            fixture.git(["config", "--add", "merge.suppressDest", pattern]);
        }
        for destination in ["main", "master", "other", "--detach"] {
            compare(&fixture, "theirs", "refs/heads/theirs", destination);
        }
    }
}
