use super::{PatternList, matches_wildcard};
use pretty_assertions::assert_eq;

#[test]
fn a_star_covers_any_number_of_characters_and_a_question_mark_one() {
    let cases = [
        ("", "", true),
        ("", "a", false),
        ("*", "", true),
        ("?", "", false),
        ("?", "a", true),
        ("?", "ab", false),
        ("*.example.com", "git.example.com", true),
        ("*.example.com", "example.com", false),
        ("*.example.com", "git.example.com.net", false),
        ("git?.example.*", "git7.example.org", true),
        ("*a*b", "xaxbxb", true),
        ("*a*b", "xaxbxc", false),
        ("a*", "b", false),
        ("git", "gitlab", false),
    ];
    for (pattern, text, expected) in cases {
        assert_eq!(
            matches_wildcard(pattern, text),
            expected,
            "{pattern} {text}",
        );
    }
}

#[test]
fn a_pattern_with_many_stars_is_decided_quickly() {
    let pattern = "*a".repeat(40);
    let text = ["a".repeat(39), "b".repeat(4000)].concat();
    assert!(!matches_wildcard(&pattern, &text));
}

#[test]
fn an_excluding_pattern_wins_wherever_it_is() {
    let list = |patterns: &str| patterns.split(',').collect::<PatternList>();
    assert!(list("*.example.com,!old.example.com").matches("git.example.com"));
    assert!(!list("*.example.com,!old.example.com").matches("old.example.com"));
    assert!(!list("!old.example.com,*.example.com").matches("old.example.com"));
    assert!(!list("!old.example.com").matches("git.example.com"));
}

#[test]
fn names_match_in_either_case() {
    let list = ["GitHub.com"].into_iter().collect::<PatternList>();
    assert!(list.matches("github.COM"));
}
