use super::write_hunks;
use crate::{HeadingRule, Text, Whitespace, compare, hunks};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

fn written(old: &str, new: &str, context: u32) -> String {
    let text = |content: &str| Text::try_from(content.as_bytes().to_vec()).expect("it is short");
    let (old, new) = (text(old), text(new));
    let blocks = compare(&old, &new, Whitespace::Compare);
    let hunks = hunks(&old, &blocks, context, &HeadingRule::default());
    let mut output = Vec::new();
    write_hunks(&mut output, (&old, &new), &hunks, &blocks).expect("a `Vec` takes everything");
    String::from_utf8(output).expect("it is text")
}

/// What git prints for the same files, without the lines that name them.
fn expected(old: &str, new: &str, context: u32) -> String {
    let fixture = Fixture::new();
    fixture.write("file", old);
    fixture.git(["add", "file"]);
    fixture.write("file", new);
    let context = format!("-U{context}");
    let diff = fixture.git(["diff", "--histogram", context.as_str(), "--", "file"]);
    let (_, hunks) = diff.split_once("\n@@").expect("there is a hunk");
    format!("@@{hunks}\n")
}

#[test]
fn hunks_are_written_like_git_does() {
    let old = "fn one() {\n    a\n    b\n    c\n    d\n}\n\nfn two() {\n    e\n    f\n}\n";
    let new = "use x;\nfn one() {\n    a\n    b\n    c\n    d\n}\n\nfn two() {\n    é\n}\nend";
    for context in [0, 1, 3, 10] {
        assert_eq!(written(old, new, context), expected(old, new, context));
    }
}

#[test]
fn an_open_end_is_marked_on_either_side() {
    let cases = [
        ("a\nb", "a\nb\n"),
        ("a\nb\n", "a\nb"),
        ("a\nb\nc", "A\nb\nc"),
        ("a", "b"),
    ];
    for (old, new) in cases {
        assert_eq!(written(old, new, 3), expected(old, new, 3));
    }
}

/// Git copies it as well, whatever the encoding.
#[test]
fn a_heading_keeps_its_bytes() {
    let text = |content: &[u8]| Text::try_from(content.to_vec()).expect("it is short");
    let old = text(b"caf\xe9()\n 1\n 2\n 3\n 4\n");
    let new = text(b"caf\xe9()\n 1\n 2\n 3\n");
    let blocks = compare(&old, &new, Whitespace::Compare);
    let hunks = hunks(&old, &blocks, 1, &HeadingRule::default());
    let mut output = Vec::new();
    write_hunks(&mut output, (&old, &new), &hunks, &blocks).expect("write to memory");
    assert!(output.starts_with(b"@@ -4,2 +4 @@ caf\xe9()\n"));
}
