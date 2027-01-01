use crate::testing::Stage;
use gitgrs_fixture::Fixture;

#[test]
fn what_another_program_does_is_shown() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Begin");
    stage.wait_until("the repository to be watched", Stage::is_watching);
    fixture.git(["branch", "made-elsewhere"]);
    stage.wait_for("made-elsewhere");
    fixture.commit_file("file", "2", "Go on");
    stage.wait_for("Go on");
}
