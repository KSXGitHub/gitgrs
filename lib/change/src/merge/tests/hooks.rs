//! The hooks of a merge, here and with git.

use super::{conflicting, diverged, into, other, run};
use crate::{
    ChangeError, Destination, FastForward, HookName, MergeOutcome,
    testing::{copy, state},
};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// Have the hooks of a merge write down the order in which they run, what is staged, which
/// files are there and which commit is checked out.
fn listen(fixture: &Fixture) {
    for name in ["pre-commit", "pre-merge-commit", "commit-msg", "post-merge"] {
        let staged = "$(git diff --cached --name-only)";
        let head = "$(git log -1 --format=%s)";
        let script = format!(r#"echo "{name}|{staged}|$(echo *)|{head}" >> .git/seen"#);
        fixture.hook(name, &script);
    }
}

#[test]
fn the_hooks_of_a_merge_see_the_same_as_with_git() {
    let fixture = diverged();
    listen(&fixture);
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    reference.git(["merge", "--quiet", "--no-ff", "--no-edit", "theirs"]);
    into(&fixture, &Destination::Head).unwrap();
    let seen = |fixture: &Fixture| String::from_utf8(fixture.read(".git/seen")).unwrap();
    assert_eq!(
        seen(&fixture),
        "pre-merge-commit|c|a b c|add b\n\
         commit-msg|c|a b c|add b\n\
         post-merge||a b c|Merge branch 'theirs'\n",
    );
    assert_eq!(seen(&fixture), seen(&reference));
}

#[test]
fn what_the_hook_stages_stays_for_the_next_commit_as_with_git() {
    let fixture = diverged();
    fixture.hook("pre-merge-commit", "echo 1 > d; git add d");
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    reference.git(["merge", "--quiet", "--no-ff", "--no-edit", "theirs"]);
    into(&fixture, &Destination::Head).unwrap();
    for fixture in [&fixture, &reference] {
        assert_eq!(fixture.git(["status", "--porcelain"]), "A  d");
        let committed = fixture.git(["ls-tree", "--name-only", "HEAD"]);
        assert_eq!(committed, "a\nb\nc");
    }
}

#[test]
fn a_hook_that_refuses_a_merge_leaves_everything_as_it_was() {
    let fixture = diverged();
    fixture.write("b", "mine");
    let before = state(&fixture, fixture.path());
    fixture.hook("pre-merge-commit", "ls; exit 1");
    let Err(ChangeError::Hook(failure)) = into(&fixture, &Destination::Head) else {
        panic!("the hook is ignored");
    };
    assert_eq!(failure.hook, HookName::PreMergeCommit);
    assert_eq!(failure.output, "a\nb\nc\n");
    assert_eq!(state(&fixture, fixture.path()), before);
}

/// `HEAD` has to stay where it is, because the index could not follow it any more.
#[test]
fn a_hook_that_takes_the_new_index_away_stops_the_merge() {
    let fixture = diverged();
    let before = state(&fixture, fixture.path());
    fixture.hook("pre-merge-commit", r#"rm "$GIT_INDEX_FILE""#);
    let outcome = into(&fixture, &Destination::Head);
    assert!(
        matches!(&outcome, Err(ChangeError::File { path, .. }) if path.ends_with("index.lock")),
        "{outcome:?}",
    );
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn the_hook_does_not_run_where_no_merge_is_checked_out() {
    let fixture = conflicting();
    fixture.hook("pre-merge-commit", "exit 1");
    let outcome = into(&fixture, &Destination::Head).unwrap();
    assert!(matches!(outcome, MergeOutcome::Conflicts(_)), "{outcome:?}");
    let fixture = diverged();
    fixture.hook("pre-merge-commit", "exit 1");
    let outcome = into(&fixture, &other()).unwrap();
    assert!(matches!(outcome, MergeOutcome::Merged(_)), "{outcome:?}");
    fixture.git(["switch", "--quiet", "--detach", "theirs~1"]);
    let source = "refs/heads/theirs";
    let outcome = run(&fixture, source, &Destination::Head, FastForward::Allow);
    assert!(matches!(outcome, Ok(MergeOutcome::FastForwarded(_))));
}
