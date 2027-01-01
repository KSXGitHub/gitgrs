use super::TextTarget;
use pretty_assertions::assert_eq;

#[test]
fn a_text_survives_every_target_that_can_hold_it() {
    for target in TextTarget::BEST_FIRST {
        assert_eq!(
            target.decode(&target.encode("naïve\n")),
            "naïve\n",
            "{target:?}",
        );
    }
    for target in [TextTarget::Utf8String, TextTarget::PlainTextUtf8] {
        assert_eq!(
            target.decode(&target.encode("tiếng 日本 🦀")),
            "tiếng 日本 🦀",
        );
    }
}

#[test]
fn a_character_outside_latin_1_is_replaced() {
    assert_eq!(TextTarget::Latin1.encode("é→ế"), [0xe9, b'?', b'?']);
}

#[test]
fn bytes_that_are_no_text_are_replaced() {
    assert_eq!(TextTarget::Utf8String.decode(b"a\xffb"), "a�b");
    assert_eq!(TextTarget::Latin1.decode(&[0xe9]), "é");
}

#[test]
fn the_zero_at_the_end_is_no_part_of_the_text() {
    assert_eq!(TextTarget::Utf8String.decode(b"text\0"), "text");
    assert_eq!(TextTarget::Latin1.decode(b"a\0b\0\0"), "a\0b");
}
