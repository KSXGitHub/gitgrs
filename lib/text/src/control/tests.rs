use super::spell_controls;
use pretty_assertions::assert_eq;

#[test]
fn control_characters_are_spelled_out_and_all_others_stay() {
    for (name, expected) in [
        ("plain", "plain"),
        ("ünï 文件 👍🏽 \\n", "ünï 文件 👍🏽 \\n"),
        ("line\nbreak", r"line\nbreak"),
        ("\ttab\r", r"\ttab\r"),
        ("\u{1b}[31m", r"\u{1b}[31m"),
        ("a\u{202E}txt.exe", r"a\u{202e}txt.exe"),
        ("a\u{2028}b", r"a\u{2028}b"),
    ] {
        assert_eq!(spell_controls(name), expected);
    }
}
