//! Merging random branches, here and with git.

use crate::{
    Destination, FastForward, MergeOutcome, MergeSource, PickOutcome, abort, checkout_conflicts,
    cherry_pick, merge,
    testing::{Dice, copy, open, random_branches, ref_name, revision, state},
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::fs;

/// The state without what has to differ: the clock, the ids of the new commits, and
/// how git calls the branch that is checked out.
fn comparable(fixture: &Fixture) -> String {
    let state = state(fixture, fixture.path());
    let kept = state.lines().filter(|line| {
        let is_new = line.starts_with("# branch.oid") || line.contains(".com> 1");
        !is_new
    });
    let text: String = kept.map(|line| format!("{line}\n")).collect();
    let tree = fixture.git(["log", "--format=%T %P %an %s", "-1"]);
    let tree = if text.contains("\nu ") {
        String::new()
    } else {
        tree
    };
    let message = fs::read_to_string(fixture.join(".git/MERGE_MSG")).unwrap_or_default();
    format!("{text}{tree}\n{message}")
        .replace("<<<<<<< HEAD", "<<<<<<< ours")
        .replace("~HEAD", "~ours")
}

#[test]
fn a_random_merge_ends_as_with_git() {
    for seed in 0..8 {
        let fixture = random_branches(&mut Dice::new(seed));
        let before = state(&fixture, fixture.path());
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        reference.try_git_in(
            reference.path(),
            ["merge", "--no-ff", "--no-edit", "theirs"],
        );
        let source = MergeSource::Ref(ref_name("refs/heads/theirs"));
        let repository = open(&fixture);
        let cancel = Cancel::default();
        let never = FastForward::Never;
        let outcome = merge(&repository, &source, &Destination::Head, never, &cancel).unwrap();
        let MergeOutcome::Conflicts(conflicts) = outcome else {
            assert_eq!(comparable(&fixture), comparable(&reference), "seed {seed}");
            continue;
        };
        assert_eq!(state(&fixture, fixture.path()), before, "seed {seed}");
        checkout_conflicts(&repository, &conflicts, &cancel).unwrap();
        assert_eq!(comparable(&fixture), comparable(&reference), "seed {seed}");
        abort(&repository, &cancel).unwrap();
        assert_eq!(state(&fixture, fixture.path()), before, "seed {seed}");
    }
}

#[test]
fn a_random_cherry_pick_ends_as_with_git() {
    for seed in 100..108 {
        let fixture = random_branches(&mut Dice::new(seed));
        let before = state(&fixture, fixture.path());
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        reference.try_git_in(reference.path(), ["cherry-pick", "theirs"]);
        let repository = open(&fixture);
        let cancel = Cancel::default();
        let theirs = revision(&fixture, "theirs");
        let outcome = cherry_pick(&repository, theirs, &Destination::Head, &cancel).unwrap();
        match outcome {
            PickOutcome::Empty => {
                assert_eq!(state(&fixture, fixture.path()), before, "seed {seed}");
                let status = reference.git(["diff", "--cached", "--name-only"]);
                assert_eq!(status, "", "seed {seed}");
            }
            PickOutcome::Committed(_) => {
                assert_eq!(comparable(&fixture), comparable(&reference), "seed {seed}");
            }
            PickOutcome::Conflicts(conflicts) => {
                checkout_conflicts(&repository, &conflicts, &cancel).unwrap();
                let label = format!("{:.7} (random)", theirs.to_string());
                let expected = comparable(&reference).replace(&label, "theirs");
                assert_eq!(comparable(&fixture), expected, "seed {seed}");
                abort(&repository, &cancel).unwrap();
                assert_eq!(state(&fixture, fixture.path()), before, "seed {seed}");
            }
        }
    }
}
