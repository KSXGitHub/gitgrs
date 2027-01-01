use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;

/// `main` and the branch `side`, which was merged, and `old` from the first commit.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\n", "Add the first file");
    fixture.git(["branch", "old"]);
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("two.txt", "two\n", "Add the second file");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("one.txt", "one\nmore\n", "Extend the first file");
    fixture.git(["merge", "--quiet", "--no-ff", "-m", "Merge side", "side"]);
    fixture.git(["tag", "v1"]);
    fixture
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("Add the first file");
    stage
}

#[test]
fn the_checked_out_branch_is_shown_first() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.frame();
    stage.picture("history");
    for text in [
        "All commits",
        "Branches",
        "HEAD -> main",
        "Merge side",
        "v1",
    ] {
        assert!(
            stage.shows(text),
            "{text} is missing from {:#?}",
            stage.texts(),
        );
    }
}

#[test]
fn another_branch_shows_its_own_commits() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("old");
    stage.wait_until("fewer commits", |stage| !stage.shows("Merge side"));
    assert!(stage.shows("Add the first file"));
}

#[test]
fn a_search_goes_from_match_to_match() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND, Key::F);
    stage.write("first");
    stage.wait_for("1 of 2");
    stage.picture("search");
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(stage.shows("2 of 2"));
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(stage.shows("1 of 2"));
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(!stage.shows("1 of 2"));
}

#[test]
fn the_columns_have_titles_on_demand() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    assert!(!stage.shows("Subject"));
    let row = stage.find("Merge side");
    let preferences = &stage.files.preferences;
    preferences.update(|preferences| preferences.general.show_column_headers = true);
    stage.wait_for("Subject");
    stage.settled_picture("column-titles");
    assert!(stage.find("Subject").bottom() < stage.find("Merge side").top());
    assert!(stage.find("Merge side").top() > row.top());
}
