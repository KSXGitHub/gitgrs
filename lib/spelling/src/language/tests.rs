use super::Language;
use pretty_assertions::assert_eq;

fn language(name: &str) -> Language {
    Language::named(name).expect("a valid name")
}

#[test]
fn a_locale_names_a_language() {
    for (locale, expected) in [
        ("en_GB.UTF-8", Some("en_GB")),
        ("vi_VN", Some("vi_VN")),
        ("de_DE@euro", Some("de_DE")),
        ("C", None),
        ("C.UTF-8", None),
        ("POSIX", None),
        ("", None),
        ("../../etc/passwd", None),
    ] {
        assert_eq!(
            Language::of_locale(locale),
            expected.map(language),
            "{locale}",
        );
    }
}

#[test]
fn a_name_cannot_leave_its_directory() {
    for name in ["", ".", "..", ".hidden", "a/b", "a b", "ä"] {
        assert_eq!(Language::named(name), None, "{name}");
    }
    assert_eq!(language("sr-Latn").to_string(), "sr-Latn");
}

#[test]
fn languages_are_compared_without_the_country() {
    assert!(language("en_US").is_akin_to(&language("en-GB")));
    assert!(language("EN").is_akin_to(&language("en_AU")));
    assert!(!language("en_US").is_akin_to(&language("eo")));
    assert!(language("en-us").is_same_as(&language("en_US")));
    assert!(!language("en_US").is_same_as(&language("en_GB")));
}
