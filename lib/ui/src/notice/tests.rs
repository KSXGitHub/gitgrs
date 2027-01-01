use super::sentence;
use pretty_assertions::assert_eq;

#[test]
fn a_sentence_starts_with_a_capital_letter_but_a_name_stays_as_it_is() {
    for (text, expected) in [
        ("it's gone", "It's gone"),
        ("the file is locked", "The file is locked"),
        ("http://host/a.git refuses", "http://host/a.git refuses"),
        ("example.com is unknown", "example.com is unknown"),
        ("src/main.rs: denied", "src/main.rs: denied"),
        ("readme: denied", "readme: denied"),
        ("", ""),
    ] {
        assert_eq!(sentence(text), expected);
    }
}
