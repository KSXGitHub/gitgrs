use crate::testing::Stage;
use egui::{Rect, vec2};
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
