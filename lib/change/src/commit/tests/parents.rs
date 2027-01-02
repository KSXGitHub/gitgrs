//! What the parents of a commit are.

use super::{raw, request, run};
use crate::{
    commit_object::{Draft, Signing},
    message::encode,
    testing::{new_fixture, open, revision},
};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitId, Role};
use pretty_assertions::assert_eq;

/// Three branches that start at the same commit, each of which adds a file. The annotated
/// tag `v1` names `one`, `nested` names `v1`, and `main` is checked out.
fn tagged() -> Fixture {
    let fixture = new_fixture();
    fixture.commit_file("file", "1", "first");
    for name in ["one", "two", "ours"] {
        fixture.git(["switch", "--quiet", "--create", name, "main"]);
        fixture.commit_file(name, "1", name);
    }
    fixture.git(["tag", "--annotate", "--message=1", "v1", "one"]);
    fixture.git(["tag", "--annotate", "--message=2", "nested", "v1"]);
    fixture.git(["switch", "--quiet", "ours"]);
    fixture
}

fn parents(fixture: &Fixture) -> Vec<String> {
    let raw = raw(fixture, "HEAD");
    let parents = raw.lines().filter_map(|line| line.strip_prefix("parent "));
    parents.map(str::to_owned).collect()
}

/// Git leaves the id of the tag in `MERGE_HEAD`.
#[test]
fn a_commit_that_ends_the_merge_of_a_tag_has_the_commit_for_a_parent() {
    for (merged, expected) in [
        (&["v1"][..], &["ours", "one"][..]),
        (&["nested"], &["ours", "one"]),
        (&["v1", "two"], &["ours", "one", "two"]),
    ] {
        let fixture = tagged();
        let before = expected.iter().map(|name| fixture.git(["rev-parse", name]));
        let expected: Vec<_> = before.collect();
        fixture.git([&["merge", "--quiet", "--no-ff", "--no-commit"], merged].concat());
        run(&fixture, &request("merge")).unwrap();
        assert_eq!(parents(&fixture), expected, "{merged:?}");
    }
}

/// Whatever goes wrong before, such a commit would make the branch unreadable.
#[test]
fn nothing_but_a_commit_becomes_a_parent() {
    let fixture = tagged();
    let repository = open(&fixture);
    let local = repository.local();
    let author = repository.signature(Role::Author).unwrap().unwrap();
    for name in ["v1", "HEAD^{tree}", "HEAD:file"] {
        let draft = Draft {
            tree: repository.empty_tree(),
            parents: vec![revision(&fixture, "HEAD"), revision(&fixture, name)],
            author: &author,
            committer: &author,
            message: encode(&local, b"text").unwrap(),
            extra_headers: Vec::new(),
        };
        let outcome: Result<CommitId, _> = draft.store(&local, Signing::Never);
        assert!(outcome.is_err(), "{name}");
    }
}
