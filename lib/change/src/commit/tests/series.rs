//! The commit that ends one of several cherry-picks or reverts, here and with git.

use super::{request, run};
use crate::{
    ResetMode, reset,
    testing::{copy, new_fixture, open, revision},
    unfinished,
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// A series of which git has done all before the first conflict, which is resolved. `main`
/// changes the file `3` alone, and every commit of the series changes the file of its number.
fn stopped(operation: &str, count: usize) -> Fixture {
    let fixture = new_fixture();
    for number in 1..=4 {
        fixture.write(number.to_string(), "1");
    }
    fixture.commit("first");
    fixture.git(["tag", "begin"]);
    if operation == "cherry-pick" {
        fixture.git(["switch", "--quiet", "--create", "other"]);
    }
    let order: Vec<usize> = if operation == "cherry-pick" {
        (1..=count).collect()
    } else {
        // The last commit is the first one that is reverted.
        (1..=count).rev().collect()
    };
    for number in order {
        fixture.commit_file(number.to_string(), "2", "change");
    }
    fixture.git(["tag", "end"]);
    if operation == "cherry-pick" {
        fixture.git(["switch", "--quiet", "main"]);
    }
    fixture.commit_file("3", "3", "ours");
    let series = [operation, "--no-edit", "begin..end"];
    let series = series
        .iter()
        .filter(|argument| operation == "revert" || **argument != "--no-edit");
    let output = fixture.try_git_in(fixture.path(), series);
    assert!(!output.status.success(), "{output:?}");
    fixture.write("3", "resolved");
    fixture.git(["add", "3"]);
    fixture
}

fn status(fixture: &Fixture) -> String {
    let status = fixture.git(["status"]);
    let (_, state) = status.split_once('\n').unwrap();
    format!("{state}{}", fixture.join(".git/sequencer").exists())
}

/// The fourth commit is still to come if there is one.
#[test]
fn the_last_commit_of_a_series_ends_it_as_with_git() {
    for operation in ["cherry-pick", "revert"] {
        for count in [3, 4] {
            let fixture = stopped(operation, count);
            let reference = Fixture::empty_directory();
            copy(&fixture, &reference);
            reference.git(["commit", "--quiet", "--message=text"]);
            run(&fixture, &request("text")).unwrap();
            assert_eq!(status(&fixture), status(&reference), "{operation} {count}");
            assert_eq!(unfinished(&open(&fixture)), None);
        }
    }
}

#[test]
fn a_reset_ends_a_series_when_git_does() {
    for count in [3, 4] {
        let fixture = stopped("cherry-pick", count);
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        reference.git(["reset", "--quiet", "--hard"]);
        let head = revision(&fixture, "HEAD");
        reset(&open(&fixture), head, ResetMode::Hard, &Cancel::default()).unwrap();
        assert_eq!(status(&fixture), status(&reference), "{count}");
    }
}
