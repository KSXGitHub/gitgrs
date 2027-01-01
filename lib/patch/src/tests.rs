use crate::{Change, Direction, Side, patch};
use pretty_assertions::assert_eq;
use proptest::prelude::*;

/// A script in the notation of a diff: the first byte of each line is its side.
fn script<'text>(lines: &[&'text str]) -> Vec<Change<'text>> {
    let change = |line: &&'text str| {
        let (side, line) = line.split_at_checked(1).expect("a side");
        let side = match side {
            "-" => Side::Old,
            "+" => Side::New,
            _ => Side::Both,
        };
        Change {
            side,
            line: line.as_bytes(),
        }
    };
    lines.iter().map(change).collect()
}

fn patched(lines: &[&str], direction: Direction, selected: &[usize]) -> String {
    let selected: Vec<_> = (0..lines.len())
        .map(|index| selected.contains(&index))
        .collect();
    let file = patch(&script(lines), direction, &selected, b"\n");
    String::from_utf8(file).expect("UTF-8 in, UTF-8 out")
}

const REPLACED: [&str; 6] = [" x\n", "-a\n", "-b\n", "+c\n", "+d\n", " y\n"];

#[test]
fn only_the_selected_lines_change() {
    let apply = |selected: &[usize]| patched(&REPLACED, Direction::Apply, selected);
    assert_eq!(apply(&[]), "x\na\nb\ny\n");
    assert_eq!(apply(&[1, 2]), "x\ny\n");
    assert_eq!(apply(&[2, 4]), "x\na\nd\ny\n");
    assert_eq!(apply(&[3]), "x\na\nb\nc\ny\n");
    assert_eq!(apply(&[1, 2, 3, 4]), "x\nc\nd\ny\n");
}

#[test]
fn undoing_puts_old_lines_before_the_new_ones() {
    let undo = |selected: &[usize]| patched(&REPLACED, Direction::Undo, selected);
    assert_eq!(undo(&[]), "x\nc\nd\ny\n");
    assert_eq!(undo(&[1]), "x\na\nc\nd\ny\n");
    assert_eq!(undo(&[4]), "x\nc\ny\n");
    assert_eq!(undo(&[1, 2, 3, 4]), "x\na\nb\ny\n");
}

#[test]
fn selecting_a_line_of_both_files_changes_nothing() {
    assert_eq!(
        patched(&REPLACED, Direction::Apply, &[0, 5]),
        "x\na\nb\ny\n",
    );
}

const GREW: [&str; 3] = ["-foo", "+foo\n", "+bar\n"];

#[test]
fn a_line_added_after_an_open_one_starts_on_its_own() {
    assert_eq!(patched(&GREW, Direction::Apply, &[1, 2]), "foo\nfoo\nbar\n");
    assert_eq!(patched(&GREW, Direction::Apply, &[2]), "foo\nbar\n");
}

#[test]
fn a_last_line_stays_open() {
    assert_eq!(patched(&GREW, Direction::Apply, &[]), "foo");
    assert_eq!(patched(&GREW, Direction::Undo, &[0, 1, 2]), "foo");
    assert_eq!(patched(&GREW, Direction::Apply, &[0, 1, 2]), "foo\nbar\n");
}

#[test]
fn the_given_ending_closes_an_open_line() {
    let file = patch(&script(&GREW), Direction::Apply, &[false, true], b"\r\n");
    assert_eq!(file, b"foo\r\nfoo\n");
}

proptest! {
    /// No length of selection, of script or of line makes it panic or lose a shared line.
    #[test]
    fn a_shared_line_is_always_kept(
        lines in prop::collection::vec("[-+ ][ab\r]{0,2}\n?", 0..12),
        selected in prop::collection::vec(any::<bool>(), 0..14),
    ) {
        let lines: Vec<_> = lines.iter().map(String::as_str).collect();
        let script = script(&lines);
        for direction in [Direction::Apply, Direction::Undo] {
            let mut file = patch(&script, direction, &selected, b"\n").into_iter();
            let shared = script.iter().filter(|change| change.side == Side::Both);
            for byte in shared.flat_map(|change| change.line) {
                prop_assert!(file.any(|other| other == *byte));
            }
        }
    }
}
