use super::{Job, STASHED};
use gitgrs_change::{ChangeError, ChangeResult};
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::sync::Arc;

fn stash_and_fail(error: fn() -> ChangeError) -> (Fixture, String) {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    fixture.write("file", "unsaved");
    let job = Job {
        title: String::new(),
        failure: "Failed",
        repository: Repository::open(fixture.path()).unwrap(),
        run: Arc::new(move |_, _| ChangeResult::Err(error())),
    };
    let message = match job.stash_and_run(&Cancel::default()) {
        Ok(outcome) => outcome.message,
        Err(notice) => notice.to_string(),
    };
    (fixture, message)
}

#[test]
fn a_failure_says_that_the_changes_are_in_the_stash() {
    let (fixture, message) = stash_and_fail(|| ChangeError::SparseIndex);
    assert_eq!(fixture.git(["stash", "show", "--name-only"]), "file");
    assert!(
        message.starts_with("Failed: ") && message.ends_with(STASHED),
        "{message}",
    );
}

#[test]
fn so_does_a_cancelled_job() {
    let (_fixture, message) = stash_and_fail(|| ChangeError::Cancelled);
    assert_eq!(message, format!("Cancelled. {STASHED}"));
}
