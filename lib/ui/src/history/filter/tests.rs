use super::criteria::{Criteria, DateBound, DateKind, Dots};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use gitgrs_git::RangeKind;
use gitgrs_text::ZonedDateTime;
use pretty_assertions::assert_eq;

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
    stage.write("main");
    stage.click("None");
    stage.wait_for("..");
    stage.click("..");
    stage.wait_until("fewer commits", |stage| !stage.shows("Add the first file"));
    assert!(stage.shows("Add the second file"));
    assert!(stage.shows("Extend the first file"));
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
