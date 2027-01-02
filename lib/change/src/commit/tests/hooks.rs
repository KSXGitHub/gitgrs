//! The hooks that run after a commit, here and with git.

use super::{amend, request, run, stage};
use crate::{
    CommitRequest,
    testing::{copy, new_fixture, revision},
};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// Have the hooks that run after a commit write down what they get and see.
fn listen(fixture: &Fixture) {
    for name in ["post-commit", "post-rewrite"] {
        let script = format!(r#"{{ echo "{name} $*"; cat; git log -1 --format=%s; }} >> seen"#);
        fixture.hook(name, &script);
    }
}

/// What the hooks have written, with names in the place of the ids.
fn seen(fixture: &Fixture, old: &str) -> String {
    let seen = String::from_utf8(fixture.read("seen")).unwrap();
    let new = fixture.git(["rev-parse", "HEAD"]);
    seen.replace(old, "OLD").replace(&new, "NEW")
}

#[test]
fn a_hook_learns_which_commit_an_amended_one_replaces_as_from_git() {
    for skip_hooks in [false, true] {
        let fixture = new_fixture();
        let old = fixture.commit("first");
        listen(&fixture);
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        let mut arguments = vec!["commit", "--quiet", "--amend", "--allow-empty", "-m", "new"];
        arguments.extend(skip_hooks.then_some("--no-verify"));
        reference.git(arguments);
        let request = CommitRequest {
            skip_hooks,
            ..amend(&fixture, "new")
        };
        run(&fixture, &request).unwrap();
        let expected = "post-commit \nnew\npost-rewrite amend\nOLD NEW\nnew\n";
        assert_eq!(seen(&fixture, &old), expected);
        assert_eq!(seen(&reference, &old), expected);
    }
}

#[test]
fn a_commit_that_replaces_none_does_not_say_so() {
    let fixture = new_fixture();
    fixture.commit("first");
    listen(&fixture);
    stage(&fixture, "a", "1");
    run(&fixture, &request("second")).unwrap();
    assert_eq!(fixture.read("seen"), b"post-commit \nsecond\n");
}

#[test]
fn a_hook_that_fails_after_an_amendment_does_not_undo_it() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.hook("post-rewrite", "echo no; exit 1");
    let committed = run(&fixture, &amend(&fixture, "new")).unwrap();
    assert_eq!(committed.commit, revision(&fixture, "HEAD"));
    let failure = committed.hook.into_result().unwrap_err();
    assert_eq!(failure.to_string(), "the post-rewrite hook failed:\nno");
}
