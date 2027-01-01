use super::{Listing, Motion, Row};
use crate::commit::{
    choice::Manner,
    files::{Files, Item, Section},
};
use gitgrs_git::{FileChange, FileMode, FileVersion, Source, Status};
use pretty_assertions::assert_eq;

fn change(path: &str) -> FileChange {
    let version = FileVersion {
        path: path.into(),
        mode: FileMode::Regular,
        source: Source::WorkDir,
    };
    FileChange {
        new: Some(version),
        ..FileChange::default()
    }
}

fn files(staged: &[&str], unstaged: &[&str], untracked: &[&str]) -> Files {
    let changes = |paths: &[&str]| paths.iter().map(|path| change(path)).collect();
    let status = Status {
        staged: changes(staged),
        unstaged: changes(unstaged),
        untracked: changes(untracked),
        ..Status::default()
    };
    Files::new(status, false, |_| true)
}

fn listing(staged: &[&str], unstaged: &[&str], untracked: &[&str]) -> Listing {
    let mut listing = Listing::default();
    listing.start(files(staged, unstaged, untracked));
    listing
}

fn chosen(listing: &Listing) -> Vec<String> {
    let path = |item: &&Item| item.path.to_string();
    listing.chosen().iter().map(path).collect()
}

fn select(listing: &mut Listing, section: Section, path: &str, manner: Manner) {
    let items = listing.files.lists.get(section).iter();
    let index = items.clone().position(|item| item.path == path.into());
    listing.select(Row::Item(section, index.expect("it is there")), manner);
}

#[test]
fn every_row_is_where_it_says() {
    let mut listing = listing(&["b", "A"], &[], &["x", "yx", "z"]);
    listing.set_filter("x");
    let rows: Vec<Row> = (0..listing.row_count())
        .map(|index| listing.row(index).expect("there are as many"))
        .collect();
    assert_eq!(
        rows,
        [
            Row::Header(Section::Staged),
            Row::Placeholder(Section::Staged),
            Row::Header(Section::Unstaged),
            Row::Placeholder(Section::Unstaged),
            Row::Header(Section::Untracked),
            Row::Item(Section::Untracked, 0),
            Row::Item(Section::Untracked, 1),
        ],
    );
    for (index, row) in rows.into_iter().enumerate() {
        assert_eq!(listing.position(row), Some(index));
    }
    assert_eq!(listing.row(7), None);
    assert_eq!(listing.position(Row::Item(Section::Untracked, 2)), None);
}

#[test]
fn files_are_sorted_whatever_their_case() {
    let mut listing = listing(&["b", "C", "a"], &[], &[]);
    listing.select(Row::Header(Section::Staged), Manner::Replace);
    assert_eq!(chosen(&listing), ["a", "b", "C"]);
}

#[test]
fn a_header_stands_for_what_the_filter_lets_through() {
    let mut listing = listing(&[], &["src/one", "src/two", "one"], &[]);
    assert_eq!(chosen(&listing).len(), 3);
    listing.set_filter("one");
    assert_eq!(chosen(&listing), ["one", "src/one"]);
    listing.set_filter("ONE");
    assert_eq!(chosen(&listing), [""; 0]);
}

#[test]
fn several_files_are_selected_in_one_section_alone() {
    let mut listing = listing(&["s"], &["a", "b", "c", "d"], &[]);
    select(&mut listing, Section::Unstaged, "b", Manner::Replace);
    select(&mut listing, Section::Unstaged, "d", Manner::Toggle);
    assert_eq!(chosen(&listing), ["b", "d"]);
    select(&mut listing, Section::Unstaged, "b", Manner::Extend);
    assert_eq!(chosen(&listing), ["b", "c", "d"]);
    select(&mut listing, Section::Unstaged, "a", Manner::Extend);
    assert_eq!(chosen(&listing), ["a", "b", "c", "d"]);
    select(&mut listing, Section::Unstaged, "c", Manner::Toggle);
    assert_eq!(chosen(&listing), ["a", "b", "d"]);
    select(&mut listing, Section::Staged, "s", Manner::Toggle);
    assert_eq!(chosen(&listing), ["s"]);
}

#[test]
fn a_header_that_cannot_be_selected_changes_nothing() {
    let mut listing = listing(&[], &["a"], &["u"]);
    listing.select(Row::Header(Section::Untracked), Manner::Replace);
    assert_eq!(chosen(&listing), ["a"]);
}

#[test]
fn a_motion_skips_what_cannot_be_selected() {
    let listing = listing(&[], &["a"], &["u", "v"]);
    let moved = |from, motion| listing.moved(Some(from), motion);
    let (staged, unstaged) = (Row::Header(Section::Staged), Row::Header(Section::Unstaged));
    let first = Row::Item(Section::Unstaged, 0);
    let untracked = |index| Row::Item(Section::Untracked, index);
    assert_eq!(moved(staged, Motion::Down(1)), Some(unstaged));
    assert_eq!(moved(unstaged, Motion::Up(1)), Some(staged));
    assert_eq!(moved(first, Motion::Down(1)), Some(untracked(0)));
    assert_eq!(moved(untracked(0), Motion::Up(1)), Some(first));
    assert_eq!(moved(first, Motion::Down(usize::MAX)), Some(untracked(1)));
    assert_eq!(moved(first, Motion::Up(usize::MAX)), Some(staged));
    assert_eq!(listing.moved(None, Motion::Down(1)), Some(staged));
}

#[test]
fn a_reload_keeps_the_selection_by_path() {
    let mut listing = listing(&[], &["b", "c"], &[]);
    select(&mut listing, Section::Unstaged, "c", Manner::Replace);
    listing.update(files(&["c"], &["a", "b", "c"], &[]));
    assert_eq!(listing.choice.section, Section::Unstaged);
    assert_eq!(chosen(&listing), ["c"]);
}

#[test]
fn a_reload_follows_files_that_went_to_another_section() {
    let mut listing = listing(&["s"], &["a", "b", "c"], &[]);
    select(&mut listing, Section::Unstaged, "a", Manner::Replace);
    select(&mut listing, Section::Unstaged, "b", Manner::Toggle);
    listing.update(files(&["a", "b", "s"], &["c"], &[]));
    assert_eq!(listing.choice.section, Section::Staged);
    assert_eq!(chosen(&listing), ["a", "b"]);
}

#[test]
fn a_reload_keeps_a_header_while_there_is_something_under_it() {
    let mut listing = listing(&["s"], &["a"], &[]);
    listing.update(files(&["s"], &["a", "b"], &[]));
    assert_eq!(chosen(&listing), ["a", "b"]);
    listing.update(files(&["a", "b", "s"], &[], &[]));
    assert_eq!(listing.choice.section, Section::Staged);
    assert_eq!(chosen(&listing), ["a", "b"]);
}

/// Otherwise the next key would stage or discard files that nobody has chosen.
#[test]
fn nothing_is_selected_once_the_selection_is_gone() {
    let header = Row::Header;
    let item = Row::Item;
    for (section, path, after, cursor) in [
        (
            Section::Staged,
            "s",
            files(&["t"], &["a"], &[]),
            Some(item(Section::Staged, 0)),
        ),
        (
            Section::Unstaged,
            "b",
            files(&["s"], &["a", "c"], &[]),
            Some(item(Section::Unstaged, 1)),
        ),
        (
            Section::Unstaged,
            "c",
            files(&["s"], &["a", "b"], &[]),
            Some(item(Section::Unstaged, 1)),
        ),
        (
            Section::Unstaged,
            "a",
            files(&["s"], &[], &["u"]),
            Some(header(Section::Unstaged)),
        ),
        (Section::Untracked, "u", files(&["s"], &["a"], &[]), None),
    ] {
        let mut listing = listing(&["s"], &["a", "b", "c"], &["u"]);
        select(&mut listing, section, path, Manner::Replace);
        listing.update(after);
        assert_eq!(chosen(&listing), [""; 0], "{path}");
        assert_eq!(listing.choice.cursor, cursor, "{path}");
    }
}

#[test]
fn a_header_stays_selected_when_nothing_is_left_under_it() {
    let mut listing = listing(&["s"], &["a"], &[]);
    listing.update(files(&["s"], &[], &[]));
    assert_eq!(chosen(&listing), [""; 0]);
    assert!(listing.choice.is_selected(Row::Header(Section::Unstaged)));
    listing.update(files(&["s"], &["b"], &[]));
    assert_eq!(chosen(&listing), ["b"]);
}

#[test]
fn the_staged_files_come_first_when_nothing_else_has_changed() {
    assert_eq!(chosen(&listing(&["s"], &[], &["u"])), ["s"]);
    assert_eq!(chosen(&listing(&["s"], &["a"], &["u"])), ["a"]);
}
