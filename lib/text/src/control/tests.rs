use super::{spell_controls, spell_controls_in_lines};
use pretty_assertions::assert_eq;

#[test]
fn control_characters_are_spelled_out_and_all_others_stay() {
    for (name, expected) in [
        ("plain", "plain"),
        (r"ünï 文件 👍🏽 \n", r"ünï 文件 👍🏽 \n"),
        ("line\nbreak", r"line\nbreak"),
        ("\ttab\r", r"\ttab\r"),
        ("\u{1b}[31m", r"\u{1b}[31m"),
        ("a\u{202E}txt.exe", r"a\u{202e}txt.exe"),
        ("a\u{2028}b", r"a\u{2028}b"),
    ] {
        assert_eq!(spell_controls(name), expected);
    }
}

/// A name with one of these looks like the one without it.
#[test]
fn what_shows_as_nothing_is_spelled_out_unless_writing_needs_it() {
    for hidden in ['\u{200B}', '\u{FEFF}', '\u{AD}', '\u{2060}', '\u{3164}'] {
        let spelled = format!("a{}b", hidden.escape_default());
        assert_eq!(spell_controls(&format!("a{hidden}b")), spelled);
    }
    for name in ["می\u{200C}رود", "👩\u{200D}💻", "❤\u{FE0F}", "a\u{3000}b"] {
        assert_eq!(spell_controls(name), name);
    }
}

#[test]
fn the_lines_of_a_text_stay_lines() {
    let text = "a\u{202E}b\r\n\tc\u{1b}";
    let spelled = "a\\u{202e}b\r\n\tc\\u{1b}";
    assert_eq!(spell_controls_in_lines(text), spelled);
}
