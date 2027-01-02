use crate::{Start, StartSelection, testing::Stage};
use egui::{Key, Modifiers, Pos2, Rect, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// Where a text is in the sidebar.
fn beside(stage: &Stage, text: &str) -> Option<Rect> {
    let mut places = stage.find_all(text).into_iter();
    let edge = stage.find("All commits").left() + 200.0;
    places.find(|place| place.left() < edge)
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("Begin");
    stage
}

#[test]
fn the_arrow_opens_a_header_and_its_name_selects_it() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.git(["tag", "v1"]);
    let mut stage = opened(&fixture);
    let header = stage.find("Tags");
    let arrow = header.left_center() - vec2(20.0, 0.0);
    stage.click_at(header.center());
    assert_eq!(beside(&stage, "v1"), None);
    stage.click_at(arrow);
    let tag = beside(&stage, "v1").expect("the header is open");
    assert!(tag.top() > header.bottom());
    stage.click_at(header.center());
    assert!(beside(&stage, "v1").is_some());
    stage.click_at(arrow);
    assert_eq!(beside(&stage, "v1"), None);
}

/// Whether anything is drawn left of a text.
fn has_icon(stage: &Stage, text: Rect) -> bool {
    let from = text.left_center() - vec2(22.0, 0.0);
    let colours = stage.colours_between(from, text.left_center() - vec2(2.0, 0.0));
    colours.iter().any(|colour| *colour != colours[0])
}

#[test]
fn what_is_under_a_header_is_indented_and_what_is_checked_out_is_marked() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.git(["branch", "other"]);
    let stage = opened(&fixture);
    let place = |text| beside(&stage, text).expect("it is in the sidebar");
    let [header, tags, main, other] = ["Branches", "Tags", "main", "other"].map(place);
    assert!((header.left() - tags.left()).abs() < 3.0);
    assert!(has_icon(&stage, header) && has_icon(&stage, tags));
    assert!(has_icon(&stage, main) && !has_icon(&stage, other));
    // The mark has room of its own.
    assert!((15.0..30.0).contains(&(main.left() - other.left())));
    let every = place("All commits");
    assert!(every.left() < other.left() && other.left() < header.left() + 10.0);
}

#[test]
fn a_long_name_is_cut_before_how_far_the_branch_is_behind() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    let name = format!("a-{}-end", "long-".repeat(20));
    fixture.git(["branch", &name]);
    fixture.commit("Go on");
    fixture.git(["branch", "--quiet", "--set-upstream-to", "main", &name]);
    let mut stage = opened(&fixture);
    stage.wait_for("1 behind");
    let behind = stage.find("1 behind");
    let cut = stage.find_cut("end").expect("the name is cut");
    let label = stage.find(&cut);
    assert!(label.right() < behind.left(), "{label} {behind}");
    assert!(label.width() > 60.0);
    assert!((label.center().y - behind.center().y).abs() < 4.0);
    let edge = stage.find("All commits").left() + 226.0;
    assert!((edge - 20.0..edge).contains(&behind.right()), "{behind}");
    stage.hover(&cut);
    stage.wait_for(&name);
}

/// `main` is checked out, and two branches begin with `fix/`.
fn with_group() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.git(["branch", "fix/one"]);
    fixture.git(["switch", "--quiet", "--create", "fix/two"]);
    fixture.commit("Second");
    fixture.git(["switch", "--quiet", "main"]);
    fixture
}

/// The middle of a row of the sidebar.
fn row(stage: &Stage, text: &str) -> Pos2 {
    let place = beside(stage, text);
    place.unwrap_or_else(|| panic!("no {text}")).center()
}

#[test]
fn a_group_opens_and_shows_the_commits_of_its_branches() {
    let fixture = with_group();
    let mut stage = opened(&fixture);
    assert!(beside(&stage, "one").is_none() && !stage.shows("Second"));
    let count = stage.find("2");
    assert!((count.center().y - row(&stage, "fix/").y).abs() < 4.0);
    stage.click_at(row(&stage, "fix/"));
    stage.wait_for("Second");
    assert_eq!(beside(&stage, "one"), None);
    stage.key(Modifiers::NONE, Key::ArrowRight);
    assert!(beside(&stage, "one").is_some());
    stage.settled_picture("branch-group");
    let arrow = beside(&stage, "fix/").expect("the header").left_center() - vec2(10.0, 0.0);
    stage.click_at(arrow);
    assert_eq!(beside(&stage, "one"), None);
}

#[test]
fn a_branch_in_a_group_has_its_menu_and_its_whole_name() {
    let fixture = with_group();
    let mut stage = opened(&fixture);
    stage.double_click("fix/");
    stage.hover("two");
    stage.wait_for("fix/two");
    stage.secondary_click_at(row(&stage, "two"));
    stage.wait_for("Copy name");
    stage.click("Copy name");
    assert_eq!(stage.copied.as_deref(), Some("fix/two"));
    stage.double_click("two");
    stage.wait_until("the other branch", |_| {
        fixture.git(["branch", "--show-current"]) == "fix/two"
    });
}

#[test]
fn the_group_of_the_branch_that_is_checked_out_is_open_at_first() {
    let fixture = with_group();
    fixture.git(["switch", "--quiet", "fix/one"]);
    let mut stage = Stage::start(Start {
        repository: Some(fixture.path().to_owned()),
        selection: StartSelection::AllCommits,
        ..Start::default()
    });
    stage.wait_for("Begin");
    assert!(beside(&stage, "one").is_some());
}

#[test]
fn a_selected_branch_stays_in_sight_when_its_new_name_is_in_a_group() {
    let fixture = with_group();
    fixture.git(["branch", "wrong"]);
    let mut stage = opened(&fixture);
    stage.click_at(row(&stage, "wrong"));
    stage.secondary_click_at(row(&stage, "wrong"));
    stage.wait_for("Rename…");
    stage.click("Rename…");
    stage.wait_for("Rename");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("fix/three");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_until("the new name", |stage| beside(stage, "three").is_some());
}

#[test]
fn a_selected_branch_stays_in_sight_when_a_group_takes_it_in() {
    let fixture = with_group();
    fixture.git(["branch", "--delete", "--force", "fix/two"]);
    let mut stage = opened(&fixture);
    stage.click_at(row(&stage, "fix/one"));
    fixture.git(["branch", "fix/three"]);
    stage.wait_until("the group", |stage| beside(stage, "three").is_some());
    assert!(beside(&stage, "one").is_some());
}

#[test]
fn every_commit_is_listed_once_the_selected_group_is_gone() {
    let fixture = with_group();
    fixture.git(["commit", "--quiet", "--allow-empty", "--message", "On main"]);
    let mut stage = opened(&fixture);
    stage.click_at(row(&stage, "fix/"));
    stage.wait_until("fewer commits", |stage| !stage.shows("On main"));
    fixture.git(["branch", "--delete", "--force", "fix/two"]);
    stage.wait_for("On main");
    assert!(beside(&stage, "fix/one").is_some());
}

#[test]
fn the_menu_of_a_header_says_whether_to_group() {
    let fixture = with_group();
    fixture.git(["remote", "add", "origin", "."]);
    let mut stage = opened(&fixture);
    for (header, has_groups) in [("Branches", false), ("Remotes", true), ("fix/", false)] {
        stage.secondary_click_at(row(&stage, header));
        stage.wait_for("Group branches by prefix");
        stage.click("Group branches by prefix");
        stage.wait_until("the other rows", |stage| {
            beside(stage, "fix/one").is_some() != has_groups
        });
        assert_eq!(beside(&stage, "fix/").is_some(), has_groups, "{header}");
    }
}

#[test]
fn every_commit_is_listed_once_groups_are_switched_off() {
    let fixture = with_group();
    fixture.git(["commit", "--quiet", "--allow-empty", "--message", "On main"]);
    let mut stage = opened(&fixture);
    stage.click_at(row(&stage, "fix/"));
    stage.wait_until("fewer commits", |stage| !stage.shows("On main"));
    let preferences = &stage.files.preferences;
    preferences.update(|preferences| preferences.history.group_branches = false);
    stage.wait_for("On main");
}

#[test]
fn a_branch_in_a_group_says_how_far_it_is_behind() {
    let fixture = with_group();
    fixture.commit("Go on");
    fixture.git(["branch", "--quiet", "--set-upstream-to", "main", "fix/one"]);
    let mut stage = opened(&fixture);
    stage.double_click("fix/");
    stage.wait_for("1 behind");
    let behind = stage.find("1 behind").center().y;
    assert!((behind - row(&stage, "one").y).abs() < 4.0);
}
