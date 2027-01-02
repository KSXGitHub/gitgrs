use super::Needle;
use pretty_assertions::assert_eq;

fn is_in(needle: &str, text: &str) -> bool {
    Needle::new(needle).expect("it is not empty").is_in(text)
}

#[test]
fn case_does_not_matter() {
    assert!(is_in("fix(UI)", "a FIX(ui): b"));
    assert!(is_in("straße", "STRASSE"));
    assert!(is_in("ΟΔΟΣ", "οδος"));
    assert!(!is_in("fix(ui)!", "a fix(ui): b"));
}

#[test]
fn a_match_can_be_at_either_end() {
    assert!(is_in("ab", "ab"));
    assert!(is_in("ab", "aab"));
    assert!(!is_in("ab", "aa"));
    assert!(!is_in("abc", "ab"));
}

/// The first is one character, the second a letter and two marks.
#[test]
fn accents_match_however_they_are_encoded() {
    assert!(is_in("Nguyễn", "nguye\u{302}\u{303}n"));
    assert!(is_in("nguye\u{302}\u{303}n", "Nguyễn"));
}

#[test]
fn a_needle_without_accents_finds_letters_with_them() {
    assert!(is_in("duong nguyen", "Đường Nguyễn"));
    assert!(!is_in("đường", "duong"));
    assert!(!is_in("đuong", "Đường"));
    assert!(!is_in("nguyên", "Nguyễn"));
}

#[test]
fn compatible_characters_are_equal() {
    assert!(is_in("file", "ﬁle"));
    assert!(is_in("2", "x²"));
}

#[test]
fn an_empty_text_is_no_needle() {
    assert_eq!(Needle::new(""), None);
}

#[test]
fn the_first_match_ends_where_the_text_up_to_there_has_it() {
    let end = |needle: &str, text: &str| Needle::new(needle).expect("not empty").end_in(text);
    assert_eq!(end("ab", ""), None);
    assert_eq!(end("ab", "aab ab"), Some(3));
    assert_eq!(end("chao", "Xin Chào, chao"), Some("Xin Chào".len()));
    for before in ["", "x", "漢字", "🦌"] {
        for count in [1, 90, 255, 256, 1000] {
            let before = before.repeat(count);
            let text = format!("{before}found, and found");
            assert_eq!(end("found", &text), Some(before.len() + 5));
            assert_eq!(end("lost", &text), None);
        }
    }
}
