use super::{Margins, subject_end};
use pretty_assertions::assert_eq;

fn overflow(message: &str, subject: Option<u32>, body: Option<u32>) -> Vec<&str> {
    let ranges = Margins { subject, body }.overflow(message).into_iter();
    ranges
        .map(|range| message.get(range).expect("whole characters"))
        .collect()
}

#[test]
fn the_subject_ends_at_the_first_blank_line() {
    assert_eq!(subject_end("one\ntwo\n \nthree"), 8);
    assert_eq!(subject_end("one"), 3);
    assert_eq!(subject_end("\none"), 0);
    assert_eq!(subject_end(""), 0);
}

#[test]
fn each_part_has_its_own_margin() {
    let message = "abcdef\nabcd\n\nabcdefgh\r\nab";
    assert_eq!(overflow(message, Some(4), Some(6)), ["ef", "gh"]);
    assert_eq!(overflow(message, None, Some(6)), ["gh"]);
    assert_eq!(overflow(message, Some(4), None), ["ef"]);
    assert_eq!(overflow(message, Some(6), Some(8)), [""; 0]);
}

/// Each of the first takes two columns, and the mark takes none.
#[test]
fn a_margin_counts_columns() {
    assert_eq!(overflow("漢字漢字", Some(5), None), ["漢字"]);
    assert_eq!(
        overflow("e\u{301}e\u{301}e\u{301}", Some(2), None),
        ["e\u{301}"],
    );
}
