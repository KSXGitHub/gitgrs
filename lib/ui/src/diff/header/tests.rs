use super::{HEIGHT, TAB_WIDTH};
use crate::{
    testing::{
        Stage,
        pictures::{BLUE, RED, svg},
        rgb,
    },
    theme::Theme,
};
use egui::{Color32, Pos2, pos2, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// How many pixels of a colour are between two places of the same height.
fn count(stage: &Stage, from: Pos2, to: Pos2, colour: Color32) -> usize {
    let colours = stage.colours_between(from, to).into_iter();
    colours.filter(|found| *found == rgb(colour)).count()
}

#[test]
fn a_header_shows_how_much_was_added_and_removed() {
    let fixture = Fixture::new();
    fixture.write("both", "1\n2\n");
    fixture.write("less", "1\n2\n");
    fixture.commit("Begin");
    fixture.write("both", "1\na\nb\nc\n");
    fixture.write("less", "");
    fixture.write("more", "1\n2\n3\n");
    fixture.write("none", "");
    fixture.commit("Change them all");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("none");
    stage.wait_for_rest();
    stage.picture("headers");
    let colours = Theme::dark().diff;
    for (name, total, added) in [
        ("both", "4", Some(0.75)),
        ("less", "2", Some(0.0)),
        ("more", "3", Some(1.0)),
        ("none", "0", None),
    ] {
        let path = stage.find(name);
        let middle = path.center().y;
        let number = stage.find_all(total).into_iter();
        let mut number = number.filter(|number| (number.center().y - middle).abs() < 4.0);
        let number = number.next_back().expect("the number is beside the name");
        let (start, end) = (pos2(number.right(), middle), pos2(path.left(), middle));
        let green = count(&stage, start, end, colours.added_count) as f32;
        let red = count(&stage, start, end, colours.removed_count) as f32;
        let Some(added) = added else {
            assert_eq!((green, red), (0.0, 0.0));
            continue;
        };
        assert!(green + red > 40.0, "{name}: {green} {red}");
        assert!(
            (green / (green + red) - added).abs() < 0.05,
            "{name}: {green} {red}",
        );
        let beyond = end - vec2(14.0, 0.0);
        assert_eq!(count(&stage, beyond, end, colours.added_count), 0);
        assert_eq!(count(&stage, beyond, end, colours.removed_count), 0);
    }
}

const TABS: [&str; 3] = ["Unif", "Split", "Image"];

/// The tabs that have a line under them, at the bottom of the header.
fn marked(stage: &Stage) -> Vec<&'static str> {
    let ink = rgb(Theme::dark().ink.on_selected);
    let is_marked = |tab: &&str| {
        let center = stage.find(tab).center();
        let mut below = (15..=HEIGHT / 2 + 2).map(|down| center + vec2(0.0, down as f32));
        below.any(|place| stage.colour_at(place) == ink)
    };
    TABS.into_iter().filter(is_marked).collect()
}

#[test]
fn the_tabs_are_beside_each_other_and_one_is_marked() {
    let fixture = Fixture::new();
    fixture.commit_file("a.svg", svg(20, 10, RED), "Draw");
    fixture.commit_file("a.svg", svg(20, 10, BLUE), "Draw again");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("@@");
    for tab in TABS {
        stage.click(tab);
        stage.send(egui::Event::PointerMoved(Pos2::ZERO));
        assert_eq!(marked(&stage), [tab]);
    }
    let [first, second, third] = TABS.map(|tab| stage.find(tab).center().x);
    for distance in [second - first, third - second] {
        assert!((distance - TAB_WIDTH).abs() < 2.0, "{distance}");
    }
}

#[test]
fn only_an_open_text_has_tabs() {
    let fixture = Fixture::new();
    fixture.write("binary", "\0");
    fixture.write("text", "line\n");
    fixture.commit("Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.click("binary");
    stage.wait_for("Binary file");
    assert!(!stage.shows("Unif"));
    stage.click("text");
    stage.wait_for("Unif");
    stage.click("text");
    stage.wait_until("the tabs to go", |stage| !stage.shows("Unif"));
}

#[test]
fn a_long_path_ends_before_the_tabs() {
    let fixture = Fixture::new();
    let name = "long-".repeat(40);
    fixture.commit_file(&name, "line\n", "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Unif");
    let start = stage.find("Unif").center().x - TAB_WIDTH / 2.0;
    let path = stage.find("long-");
    assert!(
        (10.0..60.0).contains(&(start - path.right())),
        "{path} {start}",
    );
    let end = start + 2.0 * TAB_WIDTH;
    stage.click("long-");
    stage.wait_until("the tabs to go", |stage| !stage.shows("Unif"));
    let path = stage.find("long-");
    assert!((10.0..60.0).contains(&(end - path.right())), "{path} {end}");
}

#[test]
fn the_count_leaves_out_what_the_diff_leaves_out() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "one two\nthree\n", "Begin");
    fixture.commit_file("file", "one  two\n3\n", "Change");
    let mut stage = Stage::open(&fixture);
    let counts = |stage: &Stage, count: &str| {
        let places = stage.find_all(count).into_iter();
        let heights = places.map(|place| place.center().y);
        // There is no tab while the file is read.
        let tab = stage.find_all("Unif").first().map(|tab| tab.center().y);
        let mut distances = heights.filter_map(|height| Some((height - tab?).abs()));
        distances.any(|distance| distance < 4.0)
    };
    stage.wait_for("Unif");
    stage.wait_until("the count", |stage| counts(stage, "4"));
    stage.files.preferences.update(|preferences| {
        preferences.diff.ignore_whitespace = true;
    });
    stage.wait_until("the other count", |stage| counts(stage, "2"));
}

#[test]
fn a_screen_reader_is_told_which_tab_is_the_current_one() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "line\n", "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Unif");
    for is_current in [false, true] {
        stage.click("Split");
        let told = stage.screen.told.take().expect("something is told");
        assert_eq!(told.label.as_deref(), Some("Split"));
        assert_eq!(told.selected, Some(is_current));
    }
}

#[test]
fn an_arrow_is_at_the_left_end() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "line\n", "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Unif");
    stage.send(egui::Event::PointerMoved(Pos2::ZERO));
    let path = stage.find("file").left_center();
    let [start, end] = [-110.0, -88.0].map(|across| path + vec2(across, 0.0));
    let ink = rgb(Theme::dark().ink.text);
    assert!(stage.colours_between(start, end).contains(&ink));
}
