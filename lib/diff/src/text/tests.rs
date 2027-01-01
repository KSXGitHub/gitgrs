use super::{Ending, Text};
use crate::Line;
use pretty_assertions::assert_eq;

fn text(content: &str) -> Text {
    Text::try_from(content.as_bytes().to_vec()).expect("it is short")
}

#[test]
fn a_line_ends_where_its_terminator_does() {
    let text = text("one\r\n\ntwo\nthree");
    assert_eq!(text.line_count(), 4);
    let lines: Vec<_> = text
        .all_lines()
        .iter()
        .map(|line| text.line(line))
        .collect();
    let expected: [(&[u8], _); 4] = [
        (b"one", Ending::CrLf),
        (b"", Ending::Lf),
        (b"two", Ending::Lf),
        (b"three", Ending::Missing),
    ];
    assert_eq!(lines, expected);
    assert_eq!(text.raw_line(Line(0)), b"one\r\n");
}

#[test]
fn a_line_past_the_end_is_empty() {
    assert_eq!(text("one\n").raw_line(Line(1)), b"");
    assert_eq!(text("").raw_line(Line(0)), b"");
}

#[test]
fn an_empty_text_has_no_lines() {
    assert_eq!(text("").line_count(), 0);
    assert_eq!(text("\n").line_count(), 1);
}

#[test]
fn only_a_text_that_does_not_end_in_a_newline_is_open() {
    assert!(text("one\ntwo").is_open());
    assert!(!text("one\n").is_open());
    assert!(!text("").is_open());
}

#[test]
fn an_added_line_ends_like_the_first() {
    assert_eq!(text("one\r\ntwo\n").usual_ending(), b"\r\n");
    assert_eq!(text("one\ntwo\r\n").usual_ending(), b"\n");
    assert_eq!(text("one").usual_ending(), b"\n");
}

#[test]
fn a_text_gives_its_bytes_back() {
    let text = text("one\r\ntwo");
    assert_eq!(text.bytes(), b"one\r\ntwo");
    assert_eq!(format!("{text:?}"), r#"Text("one\r\ntwo")"#);
}
