use super::{address, header};
use gitgrs_git::Identity;
use pretty_assertions::assert_eq;

fn check_address(name: &str, expected: &str) {
    let identity = Identity {
        name: name.into(),
        email: "me@example.com".into(),
    };
    assert_eq!(address(&identity), format!("{expected} <me@example.com>"));
}

#[test]
fn a_name_is_quoted_or_encoded_when_it_has_to_be() {
    check_address("Jane Doe", "Jane Doe");
    check_address(r#"J. "Jo" Doe"#, r#""J. \"Jo\" Doe""#);
    check_address("Khải", "=?UTF-8?q?Kh=E1=BA=A3i?=");
}

#[test]
fn what_looks_encoded_is_encoded() {
    assert_eq!(header("plain"), "plain");
    assert_eq!(header("=?x"), "=?UTF-8?q?=3D=3Fx?=");
    assert_eq!(header("é b"), "=?UTF-8?q?=C3=A9_b?=");
}

#[test]
fn a_word_is_filled_before_the_next_one_begins() {
    assert_eq!(header(&"é".repeat(10)).lines().count(), 1);
    assert_eq!(header(&"é".repeat(11)).lines().count(), 2);
}

#[test]
fn a_long_text_becomes_several_words_of_whole_letters() {
    let encoded = header(&"ế".repeat(30)).into_owned();
    let lines: Vec<_> = encoded.lines().collect();
    assert!(lines.len() > 1);
    for line in lines {
        assert!(line.len() <= 76, "{line}");
        assert_eq!(
            line.matches("=E1=BA=BF").count() * 9 + 12,
            line.trim().len(),
        );
    }
}
