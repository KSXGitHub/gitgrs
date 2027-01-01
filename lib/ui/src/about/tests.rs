use super::{licences, wrap};
use pretty_assertions::assert_eq;

#[test]
fn a_long_line_is_broken_between_words() {
    let line = "word ".repeat(40);
    let lines = wrap(&line);
    assert_eq!(lines.concat(), line);
    assert_eq!(lines.len(), 3);
    assert_eq!(wrap(""), [""]);
    assert_eq!(wrap(&"a".repeat(200)).len(), 1);
}

#[test]
fn everything_that_is_built_in_is_acknowledged() {
    let text = licences().join("\n");
    for part in [
        "Hoàng Văn Khải",
        "SIL OPEN FONT LICENSE",
        "UBUNTU FONT LICENCE",
        "Hack",
        "syntax",
        "musl",
        "egui 0.",
        "Mozilla Public License",
    ] {
        assert!(text.contains(part), "{part}");
    }
}
