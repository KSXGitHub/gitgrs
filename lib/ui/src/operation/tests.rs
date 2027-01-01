use crate::{notice::Notice, operation, testing::Stage};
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
