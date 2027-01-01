//! What the markers of a conflict say, here and with git.

use crate::{
    ChangeResult, Conflicts, Destination, FastForward, MergeOutcome, MergeSource, PickOutcome,
    checkout_conflicts, cherry_pick, merge, pop_stash, revert,
    testing::{copy, new_fixture, open, ref_name, revision},
};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitId, Repository};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// A file that two branches and a stash have changed, with the markers that say the most.
fn contested() -> Fixture {
    let fixture = new_fixture();
    fixture.git(["config", "merge.conflictStyle", "diff3"]);
    fixture.commit_file("file", "1\n", "Begin");
    fixture.write("file", "stashed\n");
    fixture.git(["stash", "push", "--quiet"]);
    fixture.git(["switch", "--quiet", "--create", "a/topic"]);
    fixture.commit_file("file", "2\n", "Change it\nin two lines\n\nAnd a body.");
    fixture.git(["tag", "--annotate", "--message=A tag", "v1"]);
    fixture.git(["update-ref", "refs/remotes/origin/topic", "HEAD"]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("file", "3\n", "Change it otherwise");
    fixture.commit_file("file", "4\n", "Change it again");
    fixture
}

/// What is in the file after git and after us.
fn files(git: &[&str], ours: impl FnOnce(&Fixture)) -> (String, String) {
    let fixture = contested();
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    let revision = |argument: &&str| match argument.strip_prefix('=') {
        Some(name) => revision(&fixture, name).to_string(),
        None => (*argument).to_owned(),
    };
    let arguments: Vec<_> = git.iter().map(revision).collect();
    reference.try_git_in(reference.path(), arguments);
    ours(&fixture);
    let read = |fixture: &Fixture| String::from_utf8(fixture.read("file")).unwrap();
    (read(&fixture), read(&reference))
}

fn check_out(fixture: &Fixture, conflicts: &Conflicts) {
    checkout_conflicts(&open(fixture), conflicts, &Cancel::default()).unwrap();
}

#[test]
fn the_markers_of_a_merge_are_those_of_git() {
    let refs = ["heads/a/topic", "tags/v1", "remotes/origin/topic"];
    let refs = refs.map(|name| format!("refs/{name}"));
    let sources = refs.iter().map(|name| {
        let source: fn(&Fixture, &str) -> MergeSource = |_, name| MergeSource::Ref(ref_name(name));
        (name.as_str(), name.splitn(3, '/').nth(2).unwrap(), source)
    });
    let commit: fn(&Fixture, &str) -> MergeSource =
        |fixture, name| MergeSource::Commit(revision(fixture, name));
    for (name, argument, source) in sources.chain([("a/topic", "=a/topic", commit)]) {
        let (ours, git) = files(&["merge", argument], |fixture| {
            let (source, never) = (source(fixture, name), FastForward::Never);
            let cancel = Cancel::default();
            let outcome = merge(&open(fixture), &source, &Destination::Head, never, &cancel);
            let MergeOutcome::Conflicts(conflicts) = outcome.unwrap() else {
                panic!("no conflict");
            };
            check_out(fixture, &conflicts);
        });
        assert_eq!(ours, git);
        assert!(git.contains("<<<<<<< HEAD"), "{git}");
    }
}

#[test]
fn the_markers_of_a_commit_on_its_own_are_those_of_git() {
    type Run = fn(&Repository, CommitId, &Destination, &Cancel) -> ChangeResult<PickOutcome>;
    let cases: [(&str, &str, Run); 4] = [
        ("cherry-pick", "a/topic", cherry_pick),
        ("revert", "main~1", revert),
        // They have no parent.
        ("cherry-pick", "main~2", cherry_pick),
        ("revert", "main~2", revert),
    ];
    for (command, name, run) in cases {
        let (ours, git) = files(&[command, name], |fixture| {
            let commit = revision(fixture, name);
            let outcome = run(
                &open(fixture),
                commit,
                &Destination::Head,
                &Cancel::default(),
            );
            let PickOutcome::Conflicts(conflicts) = outcome.unwrap() else {
                panic!("no conflict");
            };
            check_out(fixture, &conflicts);
        });
        assert_eq!(ours, git, "{command} {name}");
    }
}

#[test]
fn the_markers_of_a_stash_are_those_of_git() {
    let (ours, git) = files(&["stash", "pop"], |fixture| {
        let repository = open(fixture);
        let stash = repository.refs().unwrap().stashes[0].clone();
        pop_stash(&repository, &stash, &Cancel::default()).unwrap();
    });
    assert_eq!(ours, git);
    assert!(git.contains("Stash base"), "{git}");
}
