use super::opened;
use gitgrs_fixture::Fixture;
use std::fs;

/// Each look at a pipe would otherwise keep a thread, until none is left for anything else.
#[test]
fn a_pipe_in_the_place_of_a_file_keeps_nothing_waiting() {
    let fixture = Fixture::new();
    fixture.write("pipe", "text\n");
    fixture.write("other", "text\n");
    fixture.commit("Add two files");
    fs::remove_file(fixture.join("pipe")).expect("remove the file");
    fixture.make_pipe("pipe");
    fixture.write("other", "changed\n");
    let mut stage = opened(&fixture);
    for _ in 0..16 {
        stage.click("pipe");
        stage.wait_until("the reason", |stage| {
            let texts = stage.texts();
            texts
                .iter()
                .any(|text| text.ends_with("/pipe is not a regular file"))
        });
        stage.click("other");
        stage.wait_for("changed");
    }
}
