//! Setting random changes aside and making them again, here and with git.

use super::{newest, pop};
use crate::{
    ChangeError, StashOutcome, save_stash,
    testing::{Dice, PATHS, copy, files, open, random_branches, random_edits, snapshot},
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// Stage or unstage some of the changes.
fn random_staging(fixture: &Fixture, dice: &mut Dice) {
    for _ in 0..dice.roll(5) {
        let path = *dice.pick(&PATHS);
        let arguments = match dice.roll(4) {
            0 => ["rm", "--quiet", "--cached", "--force", path],
            _ => ["add", "--force", "--all", "--", path],
        };
        fixture.try_git_in(fixture.path(), arguments);
    }
}

/// The list of stashes with what each one holds.
fn stashes(fixture: &Fixture) -> String {
    let list = fixture.git(["stash", "list", "--format=%gd|%gs|%an|%T|%B"]);
    let index = fixture.try_git_in(
        fixture.path(),
        ["show", "--no-patch", "--format=%an|%T|%B|%P", "stash^2"],
    );
    format!("{list}\n{}", String::from_utf8_lossy(&index.stdout))
}

#[test]
fn random_changes_are_set_aside_and_made_again_as_with_git() {
    for seed in 0..6 {
        let mut dice = Dice::new(seed);
        let fixture = random_branches(&mut dice);
        random_edits(&fixture, &mut dice);
        random_staging(&fixture, &mut dice);
        random_edits(&fixture, &mut dice);
        let before = snapshot(&fixture, fixture.path());
        if before.contains("\n1 AD ") {
            // Git forgets that a file was deleted after it was staged as a new one.
            continue;
        }
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);

        let ours = save_stash(&open(&fixture), None, &Cancel::default());
        let theirs = reference.try_git_in(reference.path(), ["stash"]);
        let context = format!(
            "seed {seed}\n{before}\nhere: {ours:?}\ngit: {}{}",
            String::from_utf8_lossy(&theirs.stdout),
            String::from_utf8_lossy(&theirs.stderr),
        );
        match ours {
            Ok(_) => {}
            Err(ChangeError::NothingToStash) => {
                assert_eq!(snapshot(&fixture, fixture.path()), before, "{context}");
                assert_eq!(theirs.stdout, b"No local changes to save\n", "{context}");
                continue;
            }
            // Git deletes an untracked file that took the place of a directory.
            Err(ChangeError::Collisions(_)) => {
                assert_eq!(snapshot(&fixture, fixture.path()), before, "{context}");
                continue;
            }
            Err(_) => panic!("{context}"),
        }
        assert!(theirs.status.success(), "{context}");
        let states = [&fixture, &reference].map(|fixture| snapshot(fixture, fixture.path()));
        assert_eq!(states[0], states[1], "{context}");
        assert_eq!(stashes(&fixture), stashes(&reference), "{context}");

        // What the stash meets is either what it left or another branch.
        if dice.roll(3) > 0 {
            for fixture in [&fixture, &reference] {
                fixture.try_git_in(fixture.path(), ["switch", "--quiet", "theirs"]);
            }
        }
        compare_pop(&fixture, &reference, &context);
    }
}

fn compare_pop(fixture: &Fixture, reference: &Fixture, context: &str) {
    let before = snapshot(fixture, fixture.path());
    let ours = pop(fixture, &newest(fixture));
    let run = |arguments: &[&str]| reference.try_git_in(reference.path(), arguments);
    let mut theirs = run(&["stash", "pop", "--index"]);
    let is_index_kept = snapshot(reference, reference.path()) == before;
    if is_index_kept {
        theirs = run(&["stash", "pop"]);
    }
    let context = format!(
        "{context}\n{before}\nhere: {ours:?}\ngit: {}{}",
        String::from_utf8_lossy(&theirs.stdout),
        String::from_utf8_lossy(&theirs.stderr),
    );
    match ours {
        Ok(StashOutcome::Restored { is_index_restored }) => {
            assert!(theirs.status.success(), "{context}");
            // Git applies a patch to the index, and the crate merges.
            if is_index_restored == is_index_kept {
                let [ours, theirs] = [fixture, reference].map(|fixture| files(fixture.path()));
                assert_eq!(ours, theirs, "{context}");
                return;
            }
        }
        Ok(StashOutcome::Conflicts(_)) => assert!(!theirs.status.success(), "{context}"),
        Err(ChangeError::Collisions(_)) => {
            assert_eq!(snapshot(fixture, fixture.path()), before, "{context}");
            assert!(!theirs.status.success(), "{context}");
            return;
        }
        Err(_) => panic!("{context}"),
    }
    let states = [fixture, reference].map(|fixture| snapshot(fixture, fixture.path()));
    assert_eq!(states[0], states[1], "{context}");
    assert_eq!(stashes(fixture), stashes(reference), "{context}");
}
