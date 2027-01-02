use super::hidden_difference;
use pretty_assertions::assert_eq;

#[test]
fn lines_that_look_the_same_say_what_differs() {
    let cases = [
        ("a b", "a\u{a0}b", Some("space"), Some("no-break space")),
        (
            "café",
            "cafe\u{301}",
            Some("U+00E9"),
            Some("U+0065, U+0301"),
        ),
        ("end", "end  ", None, Some("2 spaces")),
        ("end \t", "end\t\t", Some("space"), Some("tab")),
        ("می\u{200c}رود", "میرود", Some("U+200C"), None),
    ];
    for (old, new, of_old, of_new) in cases {
        assert_eq!(hidden_difference(old, new).as_deref(), of_old, "{old}");
        assert_eq!(hidden_difference(new, old).as_deref(), of_new, "{new}");
    }
}

#[test]
fn a_difference_that_can_be_seen_is_not_named() {
    for (old, new) in [
        ("same", "same"),
        ("café", "cafe"),
        ("ab", "a b"),
        ("", "a"),
        // A sign is drawn for it.
        ("ab", "a\u{200b}b"),
    ] {
        assert_eq!(hidden_difference(old, new), None, "{old} {new}");
        assert_eq!(hidden_difference(new, old), None, "{new} {old}");
    }
}

#[test]
fn only_the_first_of_many_differences_are_named() {
    let (old, new) = ("1 2 3 4 5 6", "1\u{a0}2\u{a0}3\u{a0}4\u{a0}5\u{a0}6");
    let named = hidden_difference(new, old);
    let expected = "no-break space, U+0032, no-break space, U+0033, …";
    assert_eq!(named.as_deref(), Some(expected));
}
