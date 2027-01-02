//! The list of commits and what is around it.

use super::{fixture, opened, shows_details};
use crate::{
    Start, StartSelection,
    history::{HistoryView, RowKey},
    repository::Opened,
    testing::Stage,
};
use egui::{Event, Key, Modifiers, Rect, pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_history::CommitRow;
use gitgrs_settings::Column;
use pretty_assertions::assert_eq;
use std::{
    collections::BTreeSet,
    fs,
    sync::{Arc, Mutex},
};

/// Where the dot of a commit is, in points from the left of the lanes.
fn place_of_dot(stage: &Stage, subject: &str) -> usize {
    let places = stage.find_all(subject).into_iter();
    let row = places.max_by(|one, other| one.left().total_cmp(&other.left()));
    let lanes = pos2(
        stage.find("Begin").left() - 24.0,
        row.expect("it is listed").center().y,
    );
    let colours = stage.colours_between(lanes, lanes + vec2(40.0, 0.0));
    let mut place = 0;
    for run in colours.chunk_by(|one, other| one == other) {
        // A line is only two pixels wide, and there is more than that between two lanes.
        if run[0] != colours[0] && run.len() > 5 {
            return place;
        }
        place += run.len();
    }
    panic!("there is no dot before {subject}: {colours:?}");
}

/// The branch `side` has the newest commit, and would have the first lane.
#[test]
fn the_current_branch_has_the_first_lane_on_demand() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.git(["branch", "side"]);
    fixture.commit("On main");
    fixture.git(["switch", "--quiet", "side"]);
    fixture.commit("On side");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.git(["config", "gitg.mainline", "refs/heads/none"]);
    let mut stage = Stage::open(&fixture);
    stage.files.preferences.update(|preferences| {
        preferences.history.mainline_head = false;
    });
    stage.wait_for("All commits");
    stage.click("All commits");
    stage.wait_for("On side");
    stage.picture("lanes");
    let is_first = |stage: &Stage| place_of_dot(stage, "On main") < place_of_dot(stage, "On side");
    assert!(!is_first(&stage));
    stage.files.preferences.update(|preferences| {
        preferences.history.mainline_head = true;
    });
    stage.wait_until("the other order", is_first);
    fixture.git(["config", "gitg.mainline", "refs/heads/side"]);
    stage.key(Modifiers::COMMAND, Key::R);
    stage.wait_until("the configured order", |stage| !is_first(stage));
}

/// The upstream has the newest commit, and would have the first lane.
#[test]
fn the_selected_branch_has_the_first_lane_beside_its_upstream() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.commit("Go on");
    fixture.git(["branch", "upstream"]);
    fixture.git([
        "switch", "--quiet", "--create", "side", "--track", "upstream",
    ]);
    fixture.commit("On side");
    fixture.git(["switch", "--quiet", "upstream"]);
    fixture.commit("On upstream");
    fixture.git(["switch", "--quiet", "main"]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("side");
    stage.click("side");
    stage.wait_for("On upstream");
    stage.wait_until("the order", |stage| {
        place_of_dot(stage, "On side") < place_of_dot(stage, "On upstream")
    });
}

#[test]
fn the_commits_of_a_branch_stay_together_on_demand() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.git(["branch", "side"]);
    for number in 1..=2 {
        fixture.git(["switch", "--quiet", "main"]);
        fixture.commit(&format!("Main {number}"));
        fixture.git(["switch", "--quiet", "side"]);
        fixture.commit(&format!("Side {number}"));
    }
    let mut stage = Stage::open(&fixture);
    stage.files.preferences.update(|preferences| {
        preferences.history.topological_order = false;
    });
    stage.wait_for("All commits");
    stage.click("All commits");
    stage.wait_for("Main 1");
    let between = |stage: &Stage| {
        let [first, second, other] =
            ["Side 1", "Side 2", "Main 2"].map(|subject| stage.find(subject).top());
        (second..first).contains(&other)
    };
    assert!(between(&stage));
    stage.files.preferences.update(|preferences| {
        preferences.history.topological_order = true;
    });
    stage.wait_until("the other order", |stage| !between(stage));
}

#[test]
fn a_history_that_cannot_be_read_is_reported() {
    let fixture = Fixture::new();
    let id = fixture.commit("Begin");
    for subject in ["Go on", "Go further"] {
        fixture.commit(subject);
    }
    let (directory, name) = id.split_at_checked(2).expect("an id");
    let object = fixture.join(format!(".git/objects/{directory}/{name}"));
    fs::remove_file(object).expect("remove the commit");
    Stage::open(&fixture).wait_for("The history could not be read");
}

#[test]
fn a_reload_leaves_the_list_where_it_is() {
    let fixture = Fixture::new();
    for number in 100..300 {
        fixture.commit(&format!("Commit {number}"));
    }
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Commit 299");
    let list = stage.find("Commit 290");
    stage.scroll_at(list.center(), -2000.0);
    assert!(!stage.shows("Commit 290"));
    let shown = stage
        .texts()
        .into_iter()
        .filter(|text| text.starts_with("Commit 2"));
    let shown = shown
        .map(str::to_owned)
        .next_back()
        .expect("there are rows");
    fixture.git(["tag", "v1", "HEAD~199"]);
    stage.key(Modifiers::COMMAND, Key::R);
    for _ in 0..3 {
        stage.finish_jobs();
    }
    assert!(stage.shows(&shown) && !stage.shows("Commit 290"));
}

/// The commits from `first` to `last`, each after the one before.
fn commit_many(fixture: &Fixture, first: u32, last: u32) {
    for number in first..=last {
        fixture.commit(&format!("Commit {number}"));
    }
}

/// Reload, and return where a commit was before and where it is afterwards.
fn reloaded(stage: &mut Stage, kept: &str, new: &str) -> [Rect; 2] {
    let before = stage.find(kept);
    stage.key(Modifiers::COMMAND, Key::R);
    for _ in 0..3 {
        stage.finish_jobs();
    }
    assert!(!stage.shows(new), "the list went to the top");
    let after = stage.find(kept);
    stage.scroll_at(after.center(), 100_000.0);
    stage.wait_for(new);
    [before, after]
}

#[test]
fn new_commits_do_not_move_what_the_user_reads() {
    let fixture = Fixture::new();
    commit_many(&fixture, 100, 400);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Commit 400");
    let list = stage.find("Commit 395");
    stage.scroll_at(list.center(), -300.0);
    // The details still show the selected one.
    assert!(!stage.shows("Commit 399"));
    commit_many(&fixture, 401, 405);
    let [before, after] = reloaded(&mut stage, "Commit 385", "Commit 404");
    assert_eq!(after, before);
    // At the top, the newest commit appears.
    commit_many(&fixture, 406, 406);
    stage.key(Modifiers::COMMAND, Key::R);
    stage.wait_for("Commit 406");
}

/// The commit is not among the first ones that are loaded, and the one that was selected is
/// gone.
#[test]
fn a_rewritten_commit_does_not_move_what_is_far_below_it() {
    let fixture = Fixture::new();
    commit_many(&fixture, 100, 400);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Commit 400");
    // The rest of the commits comes later.
    for _ in 0..3 {
        stage.finish_jobs();
    }
    let list = stage.find("Commit 395");
    stage.scroll_at(list.center(), -5000.0);
    assert!(!stage.shows("Commit 260"));
    fixture.git([
        "commit",
        "--quiet",
        "--amend",
        "--allow-empty",
        "-m",
        "Commit 401",
    ]);
    commit_many(&fixture, 402, 403);
    let kept = stage.texts().into_iter();
    let mut kept = kept.filter(|text| text.starts_with("Commit 2") || text.starts_with("Commit 1"));
    let kept = kept.nth(3).expect("there are rows").to_owned();
    let [before, after] = reloaded(&mut stage, &kept, "Commit 402");
    assert_eq!(after, before);
}

#[test]
fn a_commit_that_is_gone_gives_way_to_the_newest() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_until("the details", |stage| shows_details(stage, "Merge side"));
    fixture.git(["reset", "--quiet", "--hard", "HEAD~1"]);
    stage.key(Modifiers::COMMAND, Key::R);
    stage.wait_until("the details of another", |stage| {
        shows_details(stage, "Extend the first file")
    });
}

/// Nothing is shown about a commit that is not in the list.
#[test]
fn a_filter_that_leaves_nothing_shows_nothing() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_until("the details", |stage| shows_details(stage, "Merge side"));
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    stage.click_right_of("Author");
    let jobs = stage.hold_jobs();
    stage.write("nobody");
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(!stage.shows("No commit passes the filter"));
    drop(jobs);
    stage.wait_for("No commit passes the filter");
    assert!(!stage.shows("Merge side") && !stage.shows("There are no commits yet"));
}

#[test]
fn a_moved_divider_stays_where_it_is() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let before = stage.files.window.get().history_sidebar;
    let edge = pos2(250.0, 600.0);
    stage.drag(edge, edge + vec2(60.0, 0.0));
    let after = stage.files.window.get().history_sidebar;
    assert!((55.0..65.0).contains(&(after - before)), "{before} {after}");
}

/// A touch screen brings the pointer and presses at once.
#[test]
fn a_divider_moves_only_from_where_it_is_pressed() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let width = |stage: &Stage| stage.files.window.get().history_sidebar;
    let before = width(&stage);
    let edge = pos2(250.0, 600.0);
    stage.send(Event::PointerMoved(edge + vec2(300.0, -100.0)));
    stage.press_and_drag_at_once(edge, edge);
    assert_eq!(width(&stage), before);
    stage.send(Event::PointerMoved(edge + vec2(300.0, -100.0)));
    stage.press_and_drag_at_once(edge, edge + vec2(3.0, 0.0));
    assert_eq!(width(&stage), before + 3.0);
}

#[test]
fn a_name_that_is_cut_is_whole_under_the_pointer() {
    let fixture = Fixture::new();
    fixture.commit("Measure the wind");
    let name = format!("a-{}-end", "long-".repeat(20));
    fixture.git(["tag", &name]);
    fixture.commit("Measure it again");
    let mut stage = Stage::open(&fixture);
    stage.wait_until("the label", |stage| stage.find_cut("end").is_some());
    let cut = stage.find_cut("end").expect("the name is cut");
    assert!(stage.find(&cut).width() < 241.0);
    let count = |stage: &Stage| stage.find_all("main").len();
    let before = count(&stage);
    stage.hover("HEAD -> main");
    stage.wait_for_rest();
    assert_eq!(count(&stage), before);
    stage.hover(&cut);
    stage.wait_for(&name);
}

#[test]
fn the_text_of_every_column_can_be_seen() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.files.preferences.update(|preferences| {
        // There is room for the first one in any case.
        preferences.general.columns = vec![Column::AuthorEmail, Column::Subject];
    });
    stage.wait_until("the other column", |stage| {
        stage.find_all("author@example.com").len() > 3
    });
    // The first row is selected.
    for place in &stage.find_all("author@example.com")[..2] {
        let beside = stage.colour_at(place.left_center() - vec2(3.0, 0.0));
        let colours = stage.colours_between(place.left_center(), place.right_center());
        assert!(colours.iter().any(|colour| *colour != beside), "{place}");
    }
}

/// Such as one that is five minutes ago, and then six.
#[test]
fn a_date_is_written_again_when_it_is_out_of_date() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    for (columns, is_due) in [
        (vec![Column::Subject], false),
        (vec![Column::Subject, Column::AuthorDate], true),
        (vec![Column::Subject, Column::CommitterDate], true),
    ] {
        stage.files.preferences.update(move |preferences| {
            preferences.general.columns.clone_from(&columns);
        });
        stage.wait_for_rest();
        let delays = Arc::new(Mutex::new(Vec::new()));
        let asked = Arc::clone(&delays);
        stage.context.set_request_repaint_callback(move |info| {
            asked.lock().expect("no panic").push(info.delay.as_secs());
        });
        stage.frame();
        let delays = delays.lock().expect("no panic");
        let is_soon = delays.iter().any(|delay| (1..=60).contains(delay));
        assert_eq!(is_soon, is_due, "{delays:?}");
    }
}

/// The list is drawn row by row, and a line goes through several of them.
#[test]
fn a_line_has_no_gap_between_two_rows() {
    let fixture = Fixture::new();
    for subject in ["Begin", "Go on", "Go further"] {
        fixture.commit(subject);
    }
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Begin");
    let (upper, lower) = (stage.find("Go on"), stage.find("Begin"));
    let dot = place_of_dot(&stage, "Begin") as f32 + 4.0;
    let lane = lower.left() - 24.0 + dot;
    let beside = stage.colour_at(lower.left_center() - vec2(3.0, 0.0));
    let rows = (0..50_u8).map(|down| upper.center().y + f32::from(down));
    for height in rows.take_while(|height| *height < lower.center().y) {
        let start = pos2(lane, height);
        let across = stage.colours_between(start, start + vec2(3.0, 0.0));
        assert!(across.iter().any(|colour| *colour != beside), "{height}");
    }
}

#[test]
fn a_subject_is_behind_the_lanes() {
    let fixture = fixture();
    let stage = opened(&fixture);
    // Only one line leads to the first commit, and two go past the second.
    let first = stage.find("HEAD -> main").left();
    let second = stage.find("Extend the first file").left();
    assert!(second > first + 8.0, "{first} {second}");
}

#[test]
fn the_open_bar_says_that_the_filter_is_at_work() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    stage.click_right_of("Paths");
    let place = stage.find("All commits");
    let jobs = stage.hold_jobs();
    stage.write("src");
    stage.wait_for("Filtering, 0 commits examined");
    stage.picture("filtering");
    assert_eq!(stage.find("All commits"), place);
    drop(jobs);
    stage.wait_until("the filter to end", |stage| !stage.shows("Filtering"));
    assert_eq!(stage.find("All commits"), place);
}

#[test]
fn a_click_on_a_label_selects_its_commit() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_until("the details", |stage| shows_details(stage, "Merge side"));
    // The sidebar has the branch as well.
    let in_list = |stage: &Stage| {
        let places = stage.find_all("old").into_iter();
        let place = places.max_by(|one, other| one.left().total_cmp(&other.left()));
        place.expect("the label is there").center()
    };
    stage.click_at(in_list(&stage));
    stage.wait_until("the details", |stage| {
        shows_details(stage, "Add the first file")
    });
    stage.key(Modifiers::NONE, Key::ArrowUp);
    stage.wait_until("the keys to work in the list", |stage| {
        !shows_details(stage, "Add the first file")
    });
    stage.secondary_click_at(in_list(&stage));
    stage.wait_for("Rename…");
}

/// Without that, a list that takes longer than the time between two changes never arrives.
#[test]
fn a_change_lets_the_loading_go_on_while_the_user_reads_further_down() {
    let fixture = Fixture::new();
    commit_many(&fixture, 100, 400);
    let mut stage = Stage::open(&fixture);
    let read = || {
        let repository = Repository::open(fixture.path()).expect("open the repository");
        Arc::new(Opened::read(repository).expect("read the repository"))
    };
    let mut view = None;
    stage.act(|env| view = Some(HistoryView::new(read(), RowKey::AllCommits, env)));
    let mut view = view.expect("it was made");
    let finish = |stage: &mut Stage, view: &mut HistoryView| {
        stage.finish_jobs();
        stage.act(|env| view.poll(env));
    };
    finish(&mut stage, &mut view);
    view.table.scroll.jump(2400);
    fixture.commit("Commit 401");
    for number in [402, 403] {
        fixture.commit(&format!("Commit {number}"));
        stage.act(|env| view.update(read(), env));
    }
    let newest = |view: &HistoryView| {
        let commit = view.loader.history().commit(CommitRow::FIRST);
        commit.expect("there is one").subject.to_string()
    };
    finish(&mut stage, &mut view);
    assert_eq!(newest(&view), "Commit 402");
    finish(&mut stage, &mut view);
    assert_eq!(newest(&view), "Commit 403");
    assert!(!view.loader.is_loading());
}

/// Each branch has a lane of its own down to the commit that it starts from.
#[test]
fn many_lanes_leave_room_for_what_the_commits_are_about() {
    let fixture = Fixture::new();
    for number in 10..50 {
        fixture.commit(&format!("Base {number}"));
    }
    for number in 10..50 {
        let start = format!("main~{}", number - 10);
        fixture.git(["switch", "--quiet", "--detach", &start]);
        fixture.commit(&format!("Work {number}"));
        fixture.git(["branch", &format!("branch{number}")]);
    }
    fixture.git(["switch", "--quiet", "main"]);
    let mut stage = Stage::start(Start {
        repository: Some(fixture.path().to_owned()),
        selection: StartSelection::AllCommits,
        ..Start::default()
    });
    stage.wait_for("Work 49");
    let list = stage.find("Work 49").center();
    let mut seen = BTreeSet::new();
    for step in 0..6 {
        stage.picture(&format!("many-lanes-{step}"));
        for text in stage.texts() {
            if text.starts_with("Work ") || text.starts_with("Base ") {
                seen.insert(text.to_owned());
            }
        }
        stage.scroll_at(list, -600.0);
    }
    assert_eq!(seen.len(), 80, "{seen:?}");
}
