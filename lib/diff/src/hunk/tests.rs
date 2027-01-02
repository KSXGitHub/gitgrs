use crate::{HeadingRule, Hunk, Text, Whitespace, compare, hunks};
use pretty_assertions::assert_eq;

fn text(content: &str) -> Text {
    Text::try_from(content.as_bytes().to_vec()).expect("it is short")
}

fn numbers(count: u32) -> String {
    (1..=count).map(|number| format!("  {number}\n")).collect()
}

fn found(old: &str, new: &str, context: u32) -> Vec<Hunk> {
    let (old, new) = (text(old), text(new));
    let blocks = compare(&old, &new, Whitespace::Compare);
    hunks(&old, &blocks, context, &HeadingRule::default())
}

fn headers(hunks: &[Hunk]) -> Vec<String> {
    hunks.iter().map(ToString::to_string).collect()
}

#[test]
fn a_hunk_has_context_on_both_sides() {
    let old = numbers(20);
    let new = old.replace("  10\n", "ten\n10\n");
    assert_eq!(headers(&found(&old, &new, 3)), ["@@ -7,7 +7,8 @@"]);
    assert_eq!(headers(&found(&old, &new, 0)), ["@@ -10 +10,2 @@"]);
}

#[test]
fn context_stops_at_the_ends_of_the_file() {
    let old = numbers(3);
    let new = old.replace("  2\n", "");
    assert_eq!(headers(&found(&old, &new, 100)), ["@@ -1,3 +1,2 @@"]);
}

#[test]
fn hunks_whose_context_would_touch_are_one() {
    let old = numbers(20);
    let apart = old.replace("  3\n", "").replace("  11\n", "");
    let hunks = found(&old, &apart, 3);
    assert_eq!(headers(&hunks), ["@@ -1,6 +1,5 @@", "@@ -8,7 +7,6 @@"]);
    assert_eq!(
        hunks
            .iter()
            .map(|hunk| hunk.blocks.clone())
            .collect::<Vec<_>>(),
        [0..1, 1..2],
    );
    let close = old.replace("  3\n", "").replace("  10\n", "");
    let hunks = found(&old, &close, 3);
    assert_eq!(headers(&hunks), ["@@ -1,13 +1,11 @@"]);
    assert_eq!(hunks.first().expect("one hunk").blocks, 0..2);
}

#[test]
fn a_file_that_is_added_or_removed_has_an_empty_side() {
    assert_eq!(headers(&found("", "a\nb\n", 3)), ["@@ -0,0 +1,2 @@"]);
    assert_eq!(headers(&found("a\n", "", 3)), ["@@ -1 +0,0 @@"]);
    assert_eq!(headers(&found("a\n", "a\n", 3)), [""; 0]);
}

#[test]
fn an_insertion_without_context_names_the_line_before() {
    assert_eq!(headers(&found("a\nb\n", "a\nx\nb\n", 0)), ["@@ -1,0 +2 @@"]);
}

/// The second hunk has no heading between itself and the first, so it repeats that one.
#[test]
fn a_heading_is_the_last_line_that_starts_with_a_name() {
    let old = format!("fn first() {{\n{}}}\n$second\n  x\n  y\n", numbers(30));
    let new = old
        .replace("  10\n", "")
        .replace("  20\n", "")
        .replace("  y\n", "");
    let hunks = found(&old, &new, 1);
    let headings: Vec<_> = hunks.iter().map(|hunk| &*hunk.heading).collect();
    assert_eq!(
        headings,
        [&b"fn first() {"[..], b"fn first() {", b"$second"],
    );
}

#[test]
fn a_long_heading_is_cut_between_characters() {
    let old = format!("a{}  \n  1\n  2\n", "é".repeat(100));
    let hunks = found(&old, &old.replace("  2\n", ""), 0);
    let heading = &hunks.first().expect("one hunk").heading;
    assert_eq!(*heading, format!("a{}", "é".repeat(39)).into_bytes());
}
