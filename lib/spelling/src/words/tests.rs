use super::{LONGEST_REACH, words};
use pretty_assertions::assert_eq;
use std::ops::Range;

fn found_in(message: &str, visible: Range<usize>) -> Vec<&str> {
    let words = words(message, visible).into_iter();
    words.map(|word| message.get(word).unwrap()).collect()
}

fn found(message: &str) -> Vec<&str> {
    found_in(message, 0..message.len())
}

#[test]
fn the_words_of_a_sentence_are_checked() {
    assert_eq!(
        found("Don't panic, naïve “reader” (or else)."),
        ["Don't", "panic", "naïve", "reader", "or", "else"],
    );
    assert_eq!(found("Sửa lỗi chính tả"), ["Sửa", "lỗi", "chính", "tả"]);
}

#[test]
fn what_no_dictionary_has_is_left_out() {
    for left_out in [
        "https://example.com/some-page",
        "somebody@example.com",
        "mailto:somebody@example.com",
        "<https://example.com>,",
        "lib/ui/src",
        "~/notes",
        "main.rs",
        "`foo bar`",
        "deadbeef",
        "0123abc",
        "x86",
        "3rd",
        "snake_case",
        "camelCase",
        "GitHub",
        "HTTP",
        "Vec::new",
        "print()",
        "fix(ui):",
        "--amend",
        "-rf",
        "key=value",
        "@somebody",
        "$HOME",
        "Option<Foo>",
        "拼写",
        "สวัสดี",
    ] {
        let message = format!("one {left_out} two");
        assert_eq!(found(&message), ["one", "two"], "{left_out}");
    }
}

#[test]
fn prose_that_looks_a_little_like_code_is_checked() {
    assert_eq!(found("- item"), ["item"]);
    assert_eq!(found("a well-known fact"), ["a", "well", "known", "fact"]);
    assert_eq!(found("one ` two"), ["one", "two"]);
    assert_eq!(found("fix: faced"), ["fix", "faced"]);
    assert_eq!(found("one`two`three"), ["one", "three"]);
}

#[test]
fn comments_and_trailers_are_left_out() {
    let message = "subject\n\nbody\n# comment\nmore: text\n\nSigned-off-by: Somebody\n  Else\nRefs: nothing\n";
    assert_eq!(found(message), ["subject", "body", "more", "text"]);
}

#[test]
fn a_last_paragraph_with_other_lines_is_no_trailer() {
    assert_eq!(found("fix: subject"), ["fix", "subject"]);
    assert_eq!(
        found("subject\n\nNote: this\nis text"),
        ["subject", "Note", "this", "is", "text"],
    );
    assert_eq!(
        found("subject\n\nNote well: this"),
        ["subject", "Note", "well", "this"],
    );
    assert_eq!(found("subject\n\n: this"), ["subject", "this"]);
}

#[test]
fn a_block_of_code_is_left_out_wherever_the_view_begins() {
    let message = "before\n```\ninside\nstill\n```\nafter\n";
    assert_eq!(found(message), ["before", "after"]);
    let inside = message.find("still").unwrap();
    assert_eq!(found_in(message, inside..message.len()), ["after"]);
}

#[test]
fn only_the_visible_lines_are_looked_at_as_a_whole() {
    let message = "first\nsecond line\nthird line\nfourth\n";
    let (from, to) = (message.find("cond").unwrap(), message.find("ird").unwrap());
    assert_eq!(
        found_in(message, from..to),
        ["second", "line", "third", "line"],
    );
    assert_eq!(found_in(message, 0..0), ["first"]);
    assert_eq!(found_in("one two", 5..6), ["one", "two"]);
    assert_eq!(found_in(message, 1000..2000), [""; 0]);
}

#[test]
fn a_line_without_end_is_looked_at_in_part() {
    let message = "äöü word ".repeat(100_000);
    let middle = message.len() / 2;
    let found = words(&message, middle..middle + 10);
    let (first, last) = (found.first().unwrap(), found.last().unwrap());
    assert!(last.end - first.start <= 2 * LONGEST_REACH + 20);
    assert!(first.start <= middle && last.end >= middle + 10);
    for word in found {
        assert!(["äöü", "word"].contains(&message.get(word).unwrap()));
    }
    let message = "ä".repeat(100_000);
    assert_eq!(words(&message, 50_001..50_011).len(), 1);
}
