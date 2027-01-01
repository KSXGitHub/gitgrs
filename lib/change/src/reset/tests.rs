use super::{ResetMode, reset};
use crate::{
    ChangeError,
    testing::{
        Dice, PATHS, conflicting_outside_of_the_sparse_checkout, copy, log, new_fixture, open,
        random_branches, random_edits, revision, snapshot, state,
    },
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

const MODES: [(ResetMode, &str); 3] = [
    (ResetMode::Soft, "--soft"),
    (ResetMode::Mixed, "--mixed"),
    (ResetMode::Hard, "--hard"),
];

fn run(fixture: &Fixture, to: &str, mode: ResetMode) -> Result<(), ChangeError> {
    let commit = revision(fixture, to);
    reset(&open(fixture), commit, mode, &Cancel::default())
}

#[test]
fn every_kind_of_reset_ends_as_with_git() {
    for seed in 0..4 {
        let mut dice = Dice::new(seed);
        let fixture = random_branches(&mut dice);
        random_edits(&fixture, &mut dice);
        for _ in 0..3 {
            fixture.try_git_in(fixture.path(), ["add", "--all", "--", *dice.pick(&PATHS)]);
        }
        random_edits(&fixture, &mut dice);
        for mode in MODES {
            compare_one_reset(&fixture, "theirs", mode);
        }
    }
}

fn compare_one_reset(fixture: &Fixture, to: &str, (mode, argument): (ResetMode, &str)) {
    let [ours, theirs] = [(); 2].map(|()| {
        let directory = Fixture::empty_directory();
        copy(fixture, &directory);
        directory
    });
    let before = state(&ours, ours.path());
    let context = format!("{argument}\n{before}");
    theirs.git(["reset", "--quiet", argument, to]);
    match run(&ours, to, mode) {
        Ok(()) => {
            let states = [&ours, &theirs].map(|copy| snapshot(copy, copy.path()));
            assert_eq!(states[0], states[1], "{context}");
        }
        // Git overwrites untracked files.
        Err(ChangeError::Collisions(_)) if mode == ResetMode::Hard => {
            assert_eq!(state(&ours, ours.path()), before, "{context}");
        }
        Err(error) => panic!("{error}: {context}"),
    }
}

#[test]
fn a_reset_is_logged_and_leaves_a_way_back() {
    for (mode, _) in MODES {
        let fixture = new_fixture();
        fixture.commit_file("a", "1", "first");
        fixture.commit_file("a", "2", "second");
        let [from, to] = ["HEAD", "HEAD~1"].map(|name| revision(&fixture, name));
        run(&fixture, "HEAD~1", mode).unwrap();
        assert_eq!(revision(&fixture, "main"), to);
        assert_eq!(revision(&fixture, "ORIG_HEAD"), from);
        for name in ["HEAD", "refs/heads/main"] {
            let entry = log(&fixture, name).pop().unwrap();
            assert!(
                entry.ends_with(&format!("\treset: moving to {to}")),
                "{entry}",
            );
        }
    }
}

#[test]
fn a_reset_ends_a_merge_unless_it_is_soft() {
    for (mode, argument) in MODES {
        let fixture = new_fixture();
        fixture.commit_file("a", "1", "first");
        fixture.git(["switch", "--quiet", "--create", "theirs"]);
        fixture.commit_file("a", "2", "theirs");
        fixture.git(["switch", "--quiet", "main"]);
        fixture.commit_file("a", "3", "ours");
        fixture.try_git_in(fixture.path(), ["merge", "theirs"]);
        let before = state(&fixture, fixture.path());
        let outcome = run(&fixture, "HEAD", mode);
        if mode == ResetMode::Soft {
            assert!(matches!(outcome, Err(ChangeError::Unfinished(_))));
            assert_eq!(state(&fixture, fixture.path()), before);
            continue;
        }
        outcome.unwrap();
        assert!(!fixture.join(".git/MERGE_HEAD").exists(), "{argument}");
        assert!(!fixture.join(".git/MERGE_MSG").exists(), "{argument}");
        assert_eq!(fixture.git(["ls-files", "--unmerged"]), "", "{argument}");
    }
}

#[test]
fn a_hard_reset_brings_deleted_files_back_but_not_those_that_a_sparse_checkout_leaves_out() {
    let fixture = new_fixture();
    fixture.write("in/a", "1");
    fixture.write("out/b", "1");
    fixture.commit("first");
    fixture.git(["sparse-checkout", "set", "in"]);
    std::fs::remove_file(fixture.join("in/a")).unwrap();
    run(&fixture, "HEAD", ResetMode::Hard).unwrap();
    assert_eq!(fixture.read("in/a"), b"1");
    assert!(!fixture.join("out").exists());
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
}

/// The user can mark a file as one to leave out without a sparse checkout.
#[test]
fn a_hard_reset_treats_a_file_that_is_marked_as_left_out_as_git_does() {
    let fixture = new_fixture();
    fixture.commit_file("a", "1", "first");
    fixture.git(["update-index", "--skip-worktree", "a"]);
    std::fs::remove_file(fixture.join("a")).unwrap();
    compare_one_reset(&fixture, "HEAD", MODES[2]);
}

#[test]
fn a_reset_gives_up_a_conflict_outside_of_the_sparse_checkout() {
    let fixture = conflicting_outside_of_the_sparse_checkout();
    fixture.try_git_in(fixture.path(), ["merge", "theirs"]);
    compare_one_reset(&fixture, "HEAD", MODES[1]);
    compare_one_reset(&fixture, "HEAD", MODES[2]);
}
