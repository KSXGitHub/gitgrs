use crate::{Start, StartSelection, testing::Stage, theme::Theme};
use egui::{Event, Key, Modifiers, MouseWheelUnit, Pos2, Rect, TouchPhase, pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_settings::{Bounded, RefOrder};
use pretty_assertions::assert_eq;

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
    opened_at(fixture, "Add the first file")
}

/// Open a repository, and wait for a commit.
fn opened_at(fixture: &Fixture, subject: &str) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for(subject);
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

#[test]
fn a_search_starts_with_what_is_typed() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.write(" ");
    assert!(!stage.shows("Filter…"));
    stage.write("s");
    stage.write("ide");
    stage.wait_for("1 of 1");
    assert!(stage.shows("side"));
}

#[test]
fn nothing_is_searched_behind_a_dialog() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND, Key::Questionmark);
    stage.wait_for("Keyboard shortcuts");
    stage.write("s");
    stage.key(Modifiers::COMMAND, Key::F);
    stage.key(Modifiers::NONE, Key::Escape);
    stage.wait_until("the dialog to close", |stage| {
        !stage.shows("Keyboard shortcuts")
    });
    assert!(!stage.shows("Filter…"));
}

#[test]
fn the_keyboard_opens_the_menu_of_a_row_and_chooses_from_it() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("Merge side");
    for (modifiers, key) in [(Modifiers::NONE, Key::Menu), (Modifiers::SHIFT, Key::F10)] {
        stage.key(modifiers, key);
        stage.wait_for("Create branch…");
        assert!(stage.find("Create branch…").top() > stage.find("Merge side").top());
        stage.key(Modifiers::NONE, Key::Escape);
        assert!(!stage.shows("Create branch…"));
    }
    stage.key(Modifiers::NONE, Key::Menu);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Create tag");
}

#[test]
fn a_list_has_the_keyboard_again_after_its_menu() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("Merge side");
    stage.key(Modifiers::NONE, Key::Menu);
    stage.key(Modifiers::NONE, Key::Escape);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    let second = fixture.git(["log", "--skip=1", "--max-count=1", "--format=%H"]);
    stage.wait_for(&second);
}

#[test]
fn the_filter_has_a_shortcut() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    stage.key(command_shift, Key::F);
    assert!(stage.shows("Paths"));
    stage.key(command_shift, Key::F);
    assert!(!stage.shows("Paths"));
}

fn current_branch(fixture: &Fixture) -> String {
    fixture.git(["branch", "--show-current"])
}

#[test]
fn a_double_click_checks_out_a_branch() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.double_click("side");
    stage.wait_for("“side” is checked out.");
    assert_eq!(current_branch(&fixture), "side");
}

#[test]
fn a_double_click_leaves_the_checked_out_branch_alone() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.double_click("main");
    stage.wait_for("Merge side");
    assert!(!stage.shows("Check out “main”"));
}

#[test]
fn a_double_click_on_a_remote_branch_asks_for_the_name_of_the_local_one() {
    let origin = fixture();
    let fixture = Fixture::new();
    let url = origin.path().to_str().expect("a temporary directory");
    fixture.git(["pull", "--quiet", url, "main"]);
    fixture.git(["remote", "add", "origin", url]);
    fixture.git(["fetch", "--quiet", "origin"]);
    let mut stage = Stage::start(Start {
        repository: Some(fixture.path().to_owned()),
        selection: StartSelection::Ref("origin/side".into()),
        ..Start::default()
    });
    stage.wait_for("side");
    stage.double_click("side");
    stage.wait_for("Check out remote branch");
}

/// The tags are under a header that is closed at first.
#[test]
fn a_ref_of_the_command_line_can_be_seen_in_the_sidebar() {
    let fixture = fixture();
    let mut stage = Stage::start(Start {
        repository: Some(fixture.path().to_owned()),
        selection: StartSelection::Ref("v1".into()),
        ..Start::default()
    });
    stage.wait_for("Merge side");
    let tags = stage.find("Tags");
    let tag = stage
        .find_all("v1")
        .into_iter()
        .find(|tag| tag.left() < 200.0);
    assert!(tag.expect("the tag is in the sidebar").top() > tags.bottom());
}

#[test]
fn a_preference_changes_the_lists_at_once() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let is_old_first = |stage: &Stage| {
        let top = |name| stage.find(name).top();
        top("old") < top("side")
    };
    assert!(!is_old_first(&stage));
    stage.files.preferences.update(|preferences| {
        preferences.history.ref_order = RefOrder::Name;
    });
    stage.wait_until("the order to change", is_old_first);
}

#[test]
fn the_upstream_joins_the_branch_as_soon_as_it_is_wanted() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "old"]);
    fixture.git(["branch", "--quiet", "--set-upstream-to", "main"]);
    let mut stage = Stage::open(&fixture);
    stage.files.preferences.update(|preferences| {
        preferences.history.show_upstream = false;
    });
    stage.wait_until("the commits of one branch", |stage| {
        stage.shows("Add the first file") && !stage.shows("Merge side")
    });
    stage.files.preferences.update(|preferences| {
        preferences.history.show_upstream = true;
    });
    stage.wait_for("Merge side");
}

#[test]
fn a_branch_without_an_upstream_is_neither_ahead_nor_behind() {
    let fixture = fixture();
    fixture.git(["branch", "--quiet", "--set-upstream-to", "main", "old"]);
    let mut stage = opened(&fixture);
    stage.wait_for("3 behind");
    fixture.git(["branch", "--unset-upstream", "old"]);
    stage.key(Modifiers::COMMAND, Key::R);
    stage.wait_until("the mark to go", |stage| !stage.shows("3 behind"));
}

#[test]
fn a_stash_says_what_is_in_it() {
    let fixture = fixture();
    fixture.write("one.txt", "changed\n");
    fixture.git(["stash", "push", "--quiet", "--message", "An idea"]);
    let mut stage = opened(&fixture);
    stage.double_click("Stash");
    stage.wait_for("stash@{0}");
    stage.hover("stash@{0}");
    stage.wait_for("On main: An idea");
}

#[test]
fn the_arrow_keys_walk_through_the_refs() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    // The commit has a label with the name of the branch.
    let is_open = |stage: &Stage| stage.find_all("old").len() == 2;
    stage.click("Branches");
    stage.key(Modifiers::NONE, Key::ArrowLeft);
    assert!(!is_open(&stage));
    stage.key(Modifiers::NONE, Key::ArrowRight);
    assert!(is_open(&stage));
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::ArrowLeft);
    assert!(is_open(&stage));
    stage.key(Modifiers::NONE, Key::ArrowLeft);
    assert!(!is_open(&stage));
}

#[test]
fn the_keyboard_goes_from_the_refs_to_the_commits_and_to_the_changes() {
    let fixture = fixture();
    let lines: String = (0..500).map(|line| format!("line {line}\n")).collect();
    fixture.commit_file("long.txt", &lines, "Add a long file");
    let mut stage = opened(&fixture);
    stage.key(Modifiers::ALT, Key::ArrowLeft);
    stage.key(Modifiers::ALT, Key::ArrowRight);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.wait_for("Merge side");
    stage.key(Modifiers::NONE, Key::ArrowUp);
    stage.wait_for("line 1");
    stage.key(Modifiers::ALT, Key::ArrowRight);
    stage.key(Modifiers::NONE, Key::End);
    stage.wait_for("line 499");
    assert!(!stage.shows("line 1"));
    stage.key(Modifiers::NONE, Key::Home);
    assert!(stage.shows("line 1"));
    stage.key(Modifiers::NONE, Key::PageDown);
    assert!(!stage.shows("line 1"));
    stage.key(Modifiers::NONE, Key::PageUp);
    assert!(stage.shows("line 1"));
}

#[test]
fn the_buttons_of_the_search_bar_go_from_match_to_match() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.write("first");
    stage.wait_for("1 of 2");
    let filter = stage.find("Filter…").left_center();
    stage.click_at(filter - vec2(26.0, 0.0));
    assert!(stage.shows("2 of 2"));
    stage.click_at(filter - vec2(56.0, 0.0));
    assert!(stage.shows("1 of 2"));
}

/// Whether the details are those of the commit, whose subject the list has as well. They draw it
/// twice, to make it bold.
fn shows_details(stage: &Stage, subject: &str) -> bool {
    stage.find_all(subject).len() == 3
}

#[test]
fn a_change_before_the_history_is_first_shown_leaves_the_newest_commit_selected() {
    let fixture = fixture();
    let mut stage = Stage::open_to_commit(&fixture);
    stage.finish_jobs();
    fixture.commit_file("three.txt", "three\n", "Add the third file");
    stage.key(Modifiers::COMMAND, Key::R);
    stage.finish_jobs();
    stage.key(Modifiers::ALT, Key::Num1);
    stage.wait_until("the newest commit", |stage| {
        shows_details(stage, "Add the third file")
    });
}

#[test]
fn the_first_commit_of_all_is_selected() {
    let fixture = Fixture::new();
    let mut stage = Stage::open(&fixture);
    stage.finish_jobs();
    fixture.commit_file("one.txt", "one\n", "Add the first file");
    stage.key(Modifiers::COMMAND, Key::R);
    stage.wait_until("the only commit", |stage| {
        shows_details(stage, "Add the first file")
    });
}

/// The commits of the branch are still being read when the repository changes.
#[test]
fn a_change_does_not_take_the_user_back_from_another_branch() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("Add the first file");
    stage.wait_until("the details", |stage| {
        shows_details(stage, "Add the first file")
    });
    let jobs = stage.hold_jobs();
    stage.click("side");
    stage.key(Modifiers::COMMAND, Key::R);
    drop(jobs);
    stage.finish_jobs();
    stage.wait_until("the newest commit of the branch", |stage| {
        shows_details(stage, "Add the second file")
    });
}

#[test]
fn subjects_are_seen_beside_long_names_in_a_small_window() {
    let fixture = Fixture::new();
    let subject = "Measure the wind";
    fixture.commit_file("file", "1", subject);
    let long = "rework-the-synchronisation-of-the-measurement-stations";
    for name in ["a", "b", "c"] {
        fixture.git(["branch", &format!("{name}/{long}")]);
    }
    let mut stage = Stage::open(&fixture);
    stage.screen.size = vec2(800.0, 600.0);
    stage.wait_for("+3");
    stage.frame();
    stage.picture("small-window");
    let in_list = |text: &str| {
        let places = stage.find_all(text).into_iter();
        places.max_by(|one, other| one.left().total_cmp(&other.left()))
    };
    let (label, subject) = (in_list("+3").unwrap(), in_list(subject).unwrap());
    assert!(label.right() < subject.left() && subject.width() > 60.0);
    assert!(subject.right() <= 800.0);
    stage.hover("+3");
    stage.wait_for(&format!("a/{long}"));
}

/// A commit can have thousands, and the list has to fit in the window.
#[test]
fn the_list_of_further_labels_has_an_end() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Measure the wind");
    let long = "the-synchronisation-of-the-measurement-stations";
    for number in 10..45 {
        fixture.git(["tag", &format!("{long}-{number}")]);
    }
    let mut stage = Stage::open(&fixture);
    let count = |stage: &Stage| {
        let texts = stage.texts().into_iter();
        texts
            .filter_map(|text| text.strip_prefix('+'))
            .next()?
            .parse()
            .ok()
    };
    stage.wait_until("the count", |stage| count(stage).is_some());
    let hidden: usize = count(&stage).unwrap();
    stage.hover(&format!("+{hidden}"));
    stage.wait_for(&format!("and {} more", hidden - 20));
}

#[test]
fn a_repository_without_commits_says_so() {
    let fixture = Fixture::new();
    Stage::open(&fixture).wait_for("There are no commits yet.\nPress Alt+2");
    let bare = Fixture::empty_directory();
    bare.git(["init", "--quiet", "--bare", "."]);
    let mut stage = Stage::open(&bare);
    stage.wait_for("There are no commits yet");
    assert!(!stage.shows("Alt+2"));
}

/// Whether there is an arrow down among the lines at the left of a subject.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is on screen"
)]
fn has_grey_beside(stage: &Stage, subject: Rect) -> bool {
    let edge = subject.left() as usize;
    (subject.top() as usize..subject.bottom() as usize).any(|top| {
        let mut row = (edge - 60..edge).map(|left| stage.pixel([left, top]));
        row.any(|pixel| pixel[..3] == [160; 3])
    })
}

/// The line of `topic` has nothing to meet for twelve rows, and ends in an arrow before.
#[test]
fn a_line_that_goes_on_for_long_is_cut_off() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "0", "Begin");
    fixture.git(["branch", "topic"]);
    for number in 1..=14 {
        fixture.commit_file("file", number.to_string(), &format!("Commit {number}"));
    }
    fixture.git(["switch", "--quiet", "topic"]);
    fixture.commit_file("other", "1", "Start a topic");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("All commits");
    stage.click("All commits");
    stage.wait_for("Commit 1");
    let arrows = |stage: &Stage| {
        let rows = (1..=14).map(|number| stage.find(&format!("Commit {number}")));
        rows.filter(|row| has_grey_beside(stage, *row)).count()
    };
    stage.picture("cut-lane");
    assert_eq!(arrows(&stage), 0);
    stage.files.preferences.update(|preferences| {
        preferences.history.collapse_lanes = true;
        preferences.history.collapse_patience = Bounded::new(0);
    });
    stage.wait_until("an arrow", |stage| arrows(stage) > 0);
}

#[test]
fn an_empty_group_says_so() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    let mut stage = opened_at(&fixture, "Begin");
    for (group, remark) in [
        ("Tags", "There are no tags"),
        ("Stash", "Nothing is stashed"),
        ("Remotes", "There are no branches of a remote"),
    ] {
        stage.click(group);
        stage.wait_for(remark);
    }
}

#[test]
fn a_remote_that_was_never_fetched_from_says_so() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    fixture.git(["remote", "add", "origin", "https://example.com/there"]);
    let mut stage = opened_at(&fixture, "Begin");
    stage.double_click("Remotes");
    stage.wait_for("origin");
    stage.click("origin");
    stage.wait_for("Nothing has been fetched from this remote yet");
}

/// Two branches can have the same newest commit, which then stays selected.
#[test]
fn another_branch_is_shown_from_its_newest_commit() {
    let fixture = Fixture::new();
    for number in 0..200 {
        fixture.commit(&format!("Commit {number}"));
    }
    fixture.git(["branch", "other"]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Commit 199");
    let list = stage.find("Commit 190");
    stage.send(Event::PointerMoved(list.center()));
    for _ in 0..5 {
        stage.send(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -1000.0),
            phase: TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
    }
    stage.wait_until("the older commits", |stage| {
        stage.shows("Commit 0") || !stage.shows("Commit 190")
    });
    stage.click("other");
    stage.wait_for("Commit 198");
}

/// A row can be cut off there, which looks like a mistake without a line.
#[test]
fn a_line_ends_the_branches_that_do_not_fit() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    let has_line = |stage: &mut Stage| {
        stage.key(Modifiers::ALT, Key::ArrowLeft);
        stage.key(Modifiers::NONE, Key::End);
        stage.click_at(pos2(1300.0, 800.0));
        // Above the two buttons, which are as high as the rest.
        stage.pixel([20, 909]) == stage.pixel([250, 700])
    };
    let mut stage = opened_at(&fixture, "Begin");
    assert!(!has_line(&mut stage));
    for number in 0..40 {
        fixture.git(["branch", &format!("branch-{number}")]);
    }
    let mut stage = opened_at(&fixture, "Begin");
    assert!(has_line(&mut stage));
}

/// The brightest shade of grey in a square that is 16 points wide.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is on screen"
)]
fn brightest(stage: &Stage, middle: Pos2) -> u8 {
    let (left, top) = (middle.x as usize - 8, middle.y as usize - 8);
    let places = (0..256).map(|place| [left + place % 16, top + place / 16]);
    let shades = places.map(|place| stage.pixel(place)[0]);
    shades.max().unwrap_or_default()
}

#[test]
fn the_buttons_between_matches_are_pale_without_a_match() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let ink = Theme::dark().ink.text.r();
    for (letters, summary, can_step) in [("first", "1 of 2", true), ("zzz", "No commit", false)] {
        stage.write(letters);
        stage.wait_for(summary);
        let filter = stage.find("Filter…").left_center();
        for distance in [26.0, 56.0] {
            let button = filter - vec2(distance, 0.0);
            let shade = brightest(&stage, button);
            assert_eq!(shade > ink / 2, can_step, "{letters}: {shade}");
        }
    }
}

#[test]
fn a_box_in_a_menu_has_an_outline() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.secondary_click("side");
    stage.wait_for("Mainline");
    stage.settled_picture("menu-box");
    let middle = stage.find("Mainline").left_center() - vec2(14.0, 0.0);
    let surface = Theme::dark().surface;
    let shade = brightest(&stage, middle);
    assert!(shade > surface.border.r(), "{shade}");
}
