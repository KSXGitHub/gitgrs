use crate::testing::Stage;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use text_block_macros::text_block_fnl;

const BEFORE: &str = text_block_fnl! {
    "/// Add two numbers."
    "fn add(left: i32, right: i32) -> i32 {"
    "    left + right"
    "}"
};
const AFTER: &str = text_block_fnl! {
    "/// Add two numbers."
    "fn add(left: i32, right: i32) -> i32 {"
    "    left.saturating_add(right)"
    "}"
    ""
    r#"const NAME: &str = "漢字";"#
};

/// A commit that changes two files and says so.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("src/lib.rs", BEFORE, "Begin");
    fixture.write("src/lib.rs", AFTER);
    fixture.write("notes.txt", "first\nsecond\n");
    fixture.commit("Saturate\n\nSee https://example.com/why for the reason.\nIt is a good one.");
    fixture
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("It is a good one.");
    stage.wait_for("src/lib.rs");
    stage
}

#[test]
fn a_commit_shows_its_message_and_its_files() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("src/lib.rs");
    stage.wait_for("left.saturating_add(right)");
    stage.picture("details");
    for text in [
        "Expand all",
        "@@ -1,4 +1,6 @@",
        "notes.txt",
        "Unif",
        "left + right",
    ] {
        assert!(
            stage.shows(text),
            "{text} is missing from {:#?}",
            stage.texts(),
        );
    }
    assert!(!stage.shows("second"));
}

#[test]
fn every_file_can_be_opened_at_once() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("Expand all");
    stage.wait_for("second");
    stage.wait_for("left + right");
    stage.click("Collapse all");
    assert!(!stage.shows("left + right"));
}

#[test]
fn a_diff_can_be_shown_side_by_side() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("src/lib.rs");
    stage.wait_for("left + right");
    let (old, new) = (
        stage.find("left + right"),
        stage.find("left.saturating_add(right)"),
    );
    assert!(old.top() < new.top());
    assert_eq!(old.left(), new.left());
    stage.click("Split");
    stage.wait_for("left + right");
    stage.picture("split");
    let (old, new) = (
        stage.find("left + right"),
        stage.find("left.saturating_add(right)"),
    );
    assert_eq!(old.top(), new.top());
    assert!(old.left() < new.left());
}
