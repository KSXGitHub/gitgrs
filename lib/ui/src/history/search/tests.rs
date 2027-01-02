use super::Search;
use crate::{
    history::tests::{brightest, fixture, opened},
    testing::{Stage, rgb},
    theme::Theme,
};
use egui::{Key, Modifiers, pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_git::{Repository, WalkRequest};
use gitgrs_history::{CommitRow, History, HistoryEvent, HistoryRequest, load};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, mem::take};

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
fn the_button_in_the_header_is_marked_while_the_search_is_open() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let header = |stage: &Stage| {
        // Through the buttons, above their icons.
        let start = pos2(0.0, 14.0);
        stage.colours_between(start, start + vec2(stage.screen.size.x, 0.0))
    };
    let closed = header(&stage);
    stage.key(Modifiers::COMMAND, Key::F);
    stage.wait_for("Filter…");
    stage.wait_for_rest();
    assert_ne!(header(&stage), closed);
    stage.key(Modifiers::NONE, Key::Escape);
    stage.wait_for_rest();
    assert_eq!(header(&stage), closed);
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

const SUBJECTS: [&str; 4] = ["Sow beans", "Water them", "Sow peas", "Pick beans"];

fn searching(text: &str) -> (Fixture, Stage) {
    let fixture = Fixture::new();
    for subject in SUBJECTS {
        fixture.commit(subject);
    }
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Sow beans");
    stage.key(Modifiers::COMMAND, Key::F);
    stage.write(text);
    (fixture, stage)
}

#[test]
fn the_keys_go_to_the_next_match_and_the_one_before() {
    let (_fixture, mut stage) = searching("beans");
    stage.wait_for("1 of 2");
    for (modifiers, key) in [
        (Modifiers::NONE, Key::ArrowDown),
        (Modifiers::NONE, Key::ArrowUp),
        (Modifiers::NONE, Key::Enter),
        (Modifiers::SHIFT, Key::Enter),
    ] {
        let is_first = stage.shows("1 of 2");
        stage.key(modifiers, key);
        assert_eq!(stage.shows("1 of 2"), !is_first, "{key:?}");
    }
    // The first of three matches has none before it.
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("e");
    stage.wait_for("1 of 4");
    for (modifiers, key) in [
        (Modifiers::NONE, Key::ArrowUp),
        (Modifiers::SHIFT, Key::Enter),
    ] {
        stage.key(modifiers, key);
    }
    assert!(stage.shows("3 of 4"));
}

#[test]
fn the_bar_says_how_far_the_search_is() {
    let (_fixture, mut stage) = searching("");
    for said in ["Searching", "No commit matches", "found"] {
        assert!(!stage.shows(said), "{said}");
    }
    let jobs = stage.hold_jobs();
    stage.write("turnips");
    assert!(stage.shows("Searching…"));
    drop(jobs);
    stage.wait_for("No commit matches");
    assert!(!stage.shows("Searching…"));
    stage.wait_for_rest();
}

#[test]
fn a_commit_that_cannot_be_read_is_counted_once_the_search_has_ended() {
    let (fixture, mut stage) = searching("");
    let lost = ["HEAD~1", "HEAD~2"].map(|revision| fixture.git(["rev-parse", revision]));
    for (id, said) in lost.iter().zip([
        "1 of 2, 1 commit could not be read",
        "1 of 2, 2 commits could not be read",
    ]) {
        let (directory, file) = id.split_at_checked(2).expect("an id");
        let object = fixture.join(".git/objects").join(directory).join(file);
        fs::remove_file(object).expect("delete a commit");
        stage.key(Modifiers::COMMAND, Key::A);
        stage.write("beans");
        stage.wait_for(said);
    }
    stage.picture("search-unreadable");
}

#[test]
fn the_matches_stand_out_in_the_list() {
    let (_fixture, mut stage) = searching("beans");
    stage.wait_for("1 of 2");
    let Theme { surface, .. } = Theme::dark();
    let fill = |subject: &str| {
        let places = stage.find_all(subject).into_iter();
        let row = places.max_by(|one, other| one.left().total_cmp(&other.left()));
        let row = row.expect("it is listed");
        stage.colour_at(pos2(row.right() + 10.0, row.center().y))
    };
    assert_eq!(fill("Pick beans"), rgb(surface.accent));
    assert_eq!(fill("Sow beans"), rgb(surface.selected));
    assert_eq!(fill("Sow peas"), rgb(surface.content));
}

/// The list of the commits of `searching`, and the search for a text in it.
struct Listed {
    repository: Repository,
    history: History,
    search: Search,
    _fixture: Fixture,
    stage: Stage,
}

impl Listed {
    /// The user is at the row `origin` and types `text`.
    fn new(text: &str, origin: usize) -> Self {
        let (fixture, stage) = searching("");
        let repository = Repository::open(fixture.path()).expect("open the repository");
        let request = HistoryRequest {
            walk: WalkRequest {
                tips: vec![repository.resolve("HEAD".into()).expect("it exists")],
                ..WalkRequest::default()
            },
            ..HistoryRequest::default()
        };
        let mut history = History::default();
        let add = |event| {
            if let HistoryEvent::Chunk(chunk) = event {
                history.push(chunk);
            }
        };
        load(&repository, &request, &Cancel::default(), add).expect("load the list");
        let mut search = Search::default();
        search.open(text, Some(CommitRow(origin)));
        Self {
            repository,
            history,
            search,
            _fixture: fixture,
            stage,
        }
    }

    /// Search what is there. Returns the row to go to.
    fn poll(&mut self, is_loading: bool) -> Option<CommitRow> {
        let mut found = None;
        for _ in 0..2 {
            let (search, repository, history) = (&mut self.search, &self.repository, &self.history);
            self.stage
                .act(|env| found = found.or(search.poll(env, repository, history, is_loading)));
            self.stage.finish_jobs();
        }
        found
    }
}

#[test]
fn a_search_goes_on_while_the_list_is_loading() {
    let mut listed = Listed::new("Sow beans", 0);
    let history = take(&mut listed.history);
    assert_eq!(listed.poll(true), None);
    assert_eq!(listed.search.summary(None), "Searching…");
    listed.history = history;
    assert_eq!(listed.poll(true), Some(CommitRow(3)));
    assert_eq!(listed.search.summary(Some(CommitRow(3))), "1 of 1");
}

#[test]
fn a_search_goes_back_to_an_earlier_match_only_once_the_list_is_complete() {
    let mut listed = Listed::new("Pick", 1);
    assert_eq!(listed.poll(true), None);
    assert_eq!(listed.poll(false), Some(CommitRow(0)));
}

#[test]
fn a_search_leaves_the_user_where_they_have_gone_meanwhile() {
    let mut listed = Listed::new("Pick", 1);
    assert_eq!(listed.poll(true), None);
    listed.search.stay();
    assert_eq!(listed.poll(false), None);
    assert_eq!(listed.search.summary(None), "1 found");
}
