use super::{CustomLink, Link, find_links};
use pretty_assertions::assert_eq;
use proptest::prelude::*;

/// Each link as it is in the text, and where it leads.
fn found<'text>(text: &'text str, custom: &[CustomLink]) -> Vec<(&'text str, String)> {
    let links = find_links(text, custom).into_iter();
    links
        .map(|Link { range, target, .. }| (text.get(range).expect("whole characters"), target))
        .collect()
}

fn addresses(text: &str) -> Vec<&str> {
    found(text, &[]).into_iter().map(|(link, _)| link).collect()
}

#[test]
fn an_address_ends_before_the_punctuation_around_it() {
    let cases = [
        (
            "See https://a.example/b?c=d#e.",
            "https://a.example/b?c=d#e",
        ),
        ("(http://a.example/b), or", "http://a.example/b"),
        ("<https://a.example>", "https://a.example"),
        ("[text](https://a.example/x)", "https://a.example/x"),
        (r#""https://a.example/"..."#, "https://a.example/"),
        ("[https://a.example/x]", "https://a.example/x"),
        ("{https://a.example/x}", "https://a.example/x"),
        ("me@my-host.dev.", "me@my-host.dev"),
        ("HTTPS://A.example!", "HTTPS://A.example"),
        ("Việt: https://a.example/đường,", "https://a.example/đường"),
    ];
    for (text, expected) in cases {
        assert_eq!(addresses(text), [expected], "{text}");
    }
}

#[test]
fn a_bracket_that_the_address_opens_is_part_of_it() {
    let address = "https://en.wikipedia.org/wiki/Rust_(language)";
    for text in [
        address.to_owned(),
        format!("{address}."),
        format!("(see {address})"),
        format!("[Rust]({address}), or"),
    ] {
        assert_eq!(addresses(&text), [address], "{text}");
    }
    let address = "https://a.example/x";
    let text = format!("[{address}]({address})");
    assert_eq!(addresses(&text), [address, address]);
}

#[test]
fn the_punctuation_of_other_languages_ends_an_address() {
    for text in [
        "見て https://a.example/x。",
        "https://a.example/x、次",
        "（https://a.example/x）次",
        "「https://a.example/x」",
        "看 https://a.example/x！",
        "« https://a.example/x »",
        "«https://a.example/x»",
        "‘https://a.example/x’",
    ] {
        assert_eq!(addresses(text), ["https://a.example/x"], "{text}");
    }
}

#[test]
fn an_email_address_can_be_in_brackets_or_after_a_colon() {
    for text in [
        "Reported by Jane (jane@a.dev)",
        "[jane@a.dev]",
        "cc:jane@a.dev",
        "jane@a.dev:",
        "（jane@a.dev）",
        "mail=jane@a.dev;",
    ] {
        assert_eq!(addresses(text), ["jane@a.dev"], "{text}");
    }
    let text = "(jane@a.dev,joe@a.dev)";
    assert_eq!(addresses(text), ["jane@a.dev", "joe@a.dev"]);
}

#[test]
fn several_addresses_are_found_in_order() {
    let text = "ébauche https://a.example x@b.dev, ftp://c.example/d";
    let expected = ["https://a.example", "x@b.dev", "ftp://c.example/d"];
    assert_eq!(addresses(text), expected);
    assert_eq!(found(text, &[])[1].1, "mailto:x@b.dev");
}

#[test]
fn an_address_can_start_inside_a_word() {
    assert_eq!(
        addresses("see:https://a.example,https"),
        ["https://a.example,https"],
    );
}

#[test]
fn what_only_looks_like_an_address_is_not_one() {
    for text in [
        "std::move",
        "12:30",
        "javascript:alert(1)",
        "https://",
        "@user",
        "a@b",
        "a@.b",
        "a@b..example",
        "lodash@4.17.21",
        "react@18.2.0-next",
        "(actions/checkout@v4)",
        "git@host.example:me/it.git",
        "ssh://git@host.example/it.git",
        "ssh://git@host.example",
    ] {
        assert_eq!(addresses(text), [""; 0], "{text}");
    }
}

#[test]
fn an_address_that_nobody_reads_is_not_one() {
    for text in [
        "Co-Authored-By: Somebody <noreply@anthropic.com>",
        "Co-authored-by: A <1+a@users.noreply.github.com>",
        "mailto:noreply@github.com",
        "mailto:noreply@github.com?subject=a",
        "mail=do-not-reply@a.dev",
        "you@example.com",
        "ann@laptop.local",
    ] {
        assert_eq!(addresses(text), [""; 0], "{text}");
    }
    let text = "noreply@github.com,jane@a.dev https://a.example/noreply@b.dev";
    let expected = ["jane@a.dev", "https://a.example/noreply@b.dev"];
    assert_eq!(addresses(text), expected);
}

/// The address is the only part of it that the program for mail gets.
#[test]
fn a_link_to_an_address_leads_to_it_alone() {
    let text = "mailto:jane@a.dev?cc=b";
    assert_eq!(found(text, &[]), [(text, "mailto:jane@a.dev".to_owned())]);
    let links = [
        custom(r"~(\w+)", r"mailto:\1@a.dev?subject=x"),
        custom("!", "mailto:noreply@a.dev"),
    ];
    let expected = ("~ann", "mailto:ann@a.dev".to_owned());
    assert_eq!(found("~ann !", &links), [expected]);
}

fn custom(pattern: &str, replacement: &str) -> CustomLink {
    CustomLink::new(pattern, replacement.to_owned()).expect("a valid pattern")
}

#[test]
fn a_custom_link_fills_in_its_groups() {
    let links = [custom(
        r"(\w+)/(\w+)#(\d+)",
        r"https://g.example/\1/\2/\3?\0\9\\",
    )];
    let expected = ("a/b#12", r"https://g.example/a/b/12?a/b#12\".to_owned());
    assert_eq!(found("see a/b#12.", &links), [expected]);
}

#[test]
fn links_do_not_overlap() {
    let links = [
        custom(r"#\d+", "first"),
        custom(r"\d+", "second"),
        custom("x*", "third"),
    ];
    let text = "https://a.example/#1 #2 3 xx";
    let targets: Vec<_> = found(text, &links)
        .into_iter()
        .map(|(_, target)| target)
        .collect();
    assert_eq!(
        targets,
        ["https://a.example/#1", "first", "second", "third"],
    );
    let custom: Vec<_> = find_links(text, &links)
        .into_iter()
        .map(|link| link.custom)
        .collect();
    assert_eq!(custom, [None, Some(0), Some(1), Some(2)]);
}

#[test]
fn custom_links_are_the_same_if_pattern_and_replacement_are() {
    let link = custom("#1", "first");
    assert_eq!(link, custom("#1", "first"));
    assert_ne!(link, custom("#2", "first"));
    assert_ne!(link, custom("#1", "second"));
}

#[test]
fn a_pattern_has_to_be_valid() {
    assert!(CustomLink::new("(", String::new()).is_err());
}

proptest! {
    #[test]
    fn links_are_parts_of_the_text_in_order(text in "([é(.<:@a]|https://|mailto:){0,20}") {
        let custom = [custom("a+.", "first"), custom("[.@é]+", "second")];
        let mut end = 0;
        for link in find_links(&text, &custom) {
            prop_assert!(end <= link.range.start && link.range.start < link.range.end);
            prop_assert!(text.get(link.range.clone()).is_some());
            end = link.range.end;
        }
    }
}
