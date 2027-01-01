use crate::{
    notice::Notice,
    operation::{self, Outcome},
    testing::Stage,
};
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use std::{thread, time::Duration};

#[test]
fn what_went_wrong_is_shown_even_if_the_operation_was_cancelled() {
    let fixture = Fixture::new();
    let mut stage = Stage::open(&fixture);
    stage.act(|env| {
        operation::start("Changing files", env, |cancel, _| {
            while !cancel.is_cancelled() {
                thread::sleep(Duration::from_millis(1));
            }
            Err(Notice::error("Failed", &"a file could not be put back"))
        });
    });
    stage.wait_for("Changing files");
    stage.click("Cancel");
    stage.wait_for("A file could not be put back");
}

fn fail(stage: &mut Stage, title: &'static str, failure: &'static str) {
    stage.act(move |env| {
        operation::start(title, env, move |_, _| {
            Err(Notice::error(failure, &"nobody answers"))
        });
    });
    stage.wait_for(failure);
}

#[test]
fn a_failure_goes_away_once_the_same_is_tried_again() {
    let fixture = Fixture::new();
    let mut stage = Stage::open(&fixture);
    fail(&mut stage, "Fetching", "Failed to fetch");
    fail(&mut stage, "Pushing", "Failed to push");
    stage.act(|env| operation::start("Fetching", env, |_, _| Ok(Outcome::done("It is here"))));
    stage.wait_for("It is here");
    assert!(stage.shows("Failed to push") && !stage.shows("Failed to fetch"));
}

#[test]
fn escape_closes_the_latest_failure() {
    let fixture = Fixture::new();
    let mut stage = Stage::open(&fixture);
    fail(&mut stage, "Fetching", "Failed to fetch");
    fail(&mut stage, "Pushing", "Failed to push");
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(stage.shows("Failed to fetch") && !stage.shows("Failed to push"));
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(!stage.shows("Failed to fetch"));
}
