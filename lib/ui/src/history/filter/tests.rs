use super::{
    FilterBar,
    criteria::{Criteria, DateBound, DateKind, Dots},
};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use gitgrs_git::RangeKind;
use gitgrs_text::ZonedDateTime;
use pretty_assertions::assert_eq;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\n", "Add the first file");
    fixture.git(["branch", "old"]);
    fixture.commit_file("src/two.txt", "two\n", "Add the second file");
    fixture.commit_file("one.txt", "one\nmore\n", "Extend the first file");
    fixture
}

fn with_filter(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("Add the first file");
    stage.key(Modifiers::COMMAND, Key::F);
    stage.click("Filter…");
    stage.wait_for("Committed");
    stage
}

fn bound(kind: DateKind, text: &str) -> DateBound {
    DateBound {
        kind,
        text: text.to_owned(),
    }
}

#[test]
fn paths_choose_the_commits_that_touch_them() {
    let fixture = fixture();
    let mut stage = with_filter(&fixture);
    stage.click_right_of("Paths");
    stage.write("src");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_until("fewer commits", |stage| {
        !stage.shows("Extend the first file")
    });
    stage.picture("filter");
    assert!(stage.shows("Add the second file"));
    stage.key(Modifiers::COMMAND, Key::F);
    stage.wait_for("A filter leaves out some commits");
    stage.picture("filter-reminder");
    stage.click("Clear");
    stage.wait_for("Extend the first file");
    assert!(!stage.shows("A filter leaves out some commits"));
}

#[test]
fn a_range_takes_the_place_of_the_sidebar() {
    let fixture = fixture();
    let mut stage = with_filter(&fixture);
    stage.click_right_of("Range");
    stage.write("old");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.key(Modifiers::NONE, Key::Tab);
    stage.write("main~1");
    stage.click("None");
    stage.wait_for("..");
    stage.click("..");
    stage.wait_until("fewer commits", |stage| {
        !stage.shows("Add the first file") && !stage.shows("Extend the first file")
    });
    assert!(stage.shows("Add the second file"));
}

#[test]
fn what_is_remembered_is_there_the_next_time() {
    let fixture = fixture();
    let mut stage = with_filter(&fixture);
    stage.click_right_of("Paths");
    stage.write("src");
    stage.click("Remember");
    stage.wait_until("fewer commits", |stage| {
        !stage.shows("Extend the first file")
    });
    stage.wait_until("the configuration", |_| {
        let listed = fixture.git(["config", "--local", "--list"]);
        listed.contains("gitg.filter.path=src")
    });
    let mut stage = Stage::open(&fixture);
    stage.wait_for("A filter leaves out some commits");
    stage.wait_for("Add the second file");
    assert!(!stage.shows("Extend the first file"));
}

#[test]
fn the_narrower_of_two_dates_counts() {
    let now = ZonedDateTime::now();
    let since = |first: &str, second: &str| {
        let criteria = Criteria {
            dates: [
                bound(DateKind::Since, first),
                bound(DateKind::Since, second),
            ],
            ..Criteria::default()
        };
        criteria.filter(&now).since
    };
    assert!(since("1 day ago", "2 days ago") > since("2 days ago", "2 days ago"));
    assert_eq!(since("1 day ago", "nonsense"), since("1 day ago", ""));
}

#[test]
fn a_date_counts_for_nothing_until_it_has_a_kind() {
    let now = ZonedDateTime::now();
    let nonsense = bound(DateKind::None, "nonsense").seconds(&now);
    assert!(nonsense.is_ok_and(|seconds| seconds.is_none()));
}

#[test]
fn a_date_without_a_text_leaves_nothing_out() {
    let mut criteria = Criteria {
        dates: [bound(DateKind::Since, " "), DateBound::default()],
        ..Criteria::default()
    };
    assert!(!criteria.leaves_out());
    criteria.dates = [bound(DateKind::None, "yesterday"), DateBound::default()];
    assert!(!criteria.leaves_out());
    criteria.dates = [bound(DateKind::Since, "yesterday"), DateBound::default()];
    assert!(criteria.leaves_out());
}

#[test]
fn a_range_needs_both_ends() {
    let mut criteria = Criteria {
        left: "a".to_owned(),
        dots: Dots::Three,
        ..Criteria::default()
    };
    assert_eq!(criteria.range(), None);
    criteria.right = "b".to_owned();
    let range = criteria.range().expect("both ends are there");
    let kind = RangeKind::Symmetric {
        with_merge_bases: false,
    };
    assert_eq!(range.kind, kind);
    criteria.dots = Dots::None;
    assert_eq!(criteria.range(), None);
}

#[test]
fn forgetting_a_filter_empties_the_configuration() {
    let kept = Criteria {
        paths: "src".to_owned(),
        only_labelled: true,
        is_kept: true,
        ..Criteria::default()
    };
    let forgotten = Criteria {
        is_kept: false,
        ..kept.clone()
    };
    let keys = |changes: Vec<(&'static str, bstr::BString)>| -> Vec<String> {
        let changes = changes.into_iter();
        changes
            .map(|(key, value)| format!("{key}={value}"))
            .collect()
    };
    let expected = |values: [&str; 3]| {
        let [kept, paths, labels] = values;
        vec![
            format!("gitg.filter.path-use-repo-config={kept}"),
            format!("gitg.filter.path={paths}"),
            format!("gitg.filter.decorated={labels}"),
        ]
    };
    let written = keys(kept.configuration(&Criteria::default()));
    assert_eq!(written, expected(["true", "src", "true"]));
    let removed = keys(forgotten.configuration(&kept));
    assert_eq!(removed, expected(["", "", ""]));
    assert_eq!(keys(kept.configuration(&kept)), Vec::<String>::new());
}

const NOTHING: &str = "No commit passes the filter";

/// The list would flicker with every letter.
#[test]
fn a_text_counts_once_the_user_pauses() {
    let fixture = fixture();
    let mut stage = with_filter(&fixture);
    stage.stand_still();
    stage.click_right_of("Author");
    stage.write("nobody");
    for _ in 0..5 {
        stage.finish_jobs();
    }
    assert!(!stage.shows(NOTHING));
    stage.go_on();
    stage.wait_for(NOTHING);
    stage.click("Clear");
    stage.wait_for("Add the first file");
}

/// Nothing else would wake the window.
#[test]
fn a_window_wakes_up_when_the_pause_is_over() {
    let fixture = fixture();
    let mut stage = with_filter(&fixture);
    stage.stand_still();
    stage.click_right_of("Author");
    stage.finish_jobs();
    stage.context.all_styles_mut(|style| {
        // It wakes the window as often.
        style.visuals.text_cursor.blink = false;
    });
    let is_asked = Arc::new(AtomicBool::new(false));
    let asked = Arc::clone(&is_asked);
    stage.context.set_request_repaint_callback(move |info| {
        if (0.3..=0.5).contains(&info.delay.as_secs_f32()) {
            asked.store(true, Ordering::Relaxed);
        }
    });
    stage.write("nobody");
    stage.wait_until("a call in time", |_| is_asked.load(Ordering::Relaxed));
}

#[test]
fn a_date_is_entered_once_its_kind_is_chosen() {
    let fixture = fixture();
    let mut stage = with_filter(&fixture);
    assert!(!stage.shows("This is not a date"));
    assert!(stage.find("Committed").left() < stage.find("and").left());
    let field = stage.find("2 weeks ago").center();
    stage.click_at(field);
    stage.write("1");
    assert_eq!(stage.find_all("2 weeks ago").len(), 2);
    stage.click("any time");
    stage.wait_for("since");
    stage.click("since");
    stage.click_at(field);
    stage.write("x");
    stage.wait_for("This is not a date");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("2100-01-01");
    stage.wait_for(NOTHING);
    assert!(!stage.shows("This is not a date"));
}

#[test]
fn only_three_dots_have_a_common_ancestor() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "old"]);
    fixture.commit_file("three.txt", "3\n", "Add the third file");
    let mut stage = with_filter(&fixture);
    stage.click_right_of("Range");
    stage.write("old");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.key(Modifiers::NONE, Key::Tab);
    stage.write("main");
    let choose = |stage: &mut Stage, from: &str, to: &str| {
        stage.click(from);
        stage.wait_until("the list", |stage| stage.find_all(to).len() == 1);
        stage.click(to);
    };
    choose(&mut stage, "None", "..");
    stage.click("Show common ancestry");
    stage.wait_until("fewer commits", |stage| !stage.shows("Add the first file"));
    choose(&mut stage, "..", "...");
    stage.wait_for("Add the second file");
    stage.finish_jobs();
    assert!(!stage.shows("Add the first file"));
    stage.click("Show common ancestry");
    stage.wait_for("Add the first file");
}

#[test]
fn what_is_wrong_with_a_range_is_said_beside_it() {
    let fixture = fixture();
    let mut stage = with_filter(&fixture);
    stage.click_right_of("Range");
    stage.write("nowhere");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.key(Modifiers::NONE, Key::Tab);
    stage.write("main");
    stage.click("None");
    stage.wait_for("..");
    stage.click("..");
    stage.wait_until("the problem", |stage| {
        let range = stage.find("Range").center().y;
        let texts = stage
            .texts()
            .into_iter()
            .filter(|text| text.contains("nowhere"));
        let places = texts.map(|text| stage.find(text));
        places
            .filter(|place| (place.center().y - range).abs() < 8.0)
            .count()
            == 2
    });
    assert!(!stage.shows("The history could not be read"));
}

#[test]
fn commits_without_a_label_are_left_out_on_demand() {
    let fixture = fixture();
    let mut stage = with_filter(&fixture);
    stage.click("Only commits with a label");
    stage.wait_until("fewer commits", |stage| !stage.shows("Add the second file"));
    assert!(stage.shows("Add the first file") && stage.shows("Extend the first file"));
    stage.click("Filter…");
    stage.wait_for("A filter leaves out some commits");
    stage.click("Change");
    stage.wait_for("Only commits with a label");
    stage.click("Filter…");
    assert!(!stage.shows("Only commits with a label"));
    stage.click("Clear");
    stage.wait_for("Add the second file");
}

/// The box is about the next filter as well.
#[test]
fn a_cleared_filter_is_still_remembered() {
    let mut bar = FilterBar::default();
    bar.criteria.is_kept = true;
    bar.criteria.paths = "src".to_owned();
    bar.clear();
    let expected = Criteria {
        is_kept: true,
        ..Criteria::default()
    };
    assert_eq!(bar.criteria, expected);
}
