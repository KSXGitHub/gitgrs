use super::RefNames;
use gix::bstr::ByteSlice;
use pretty_assertions::assert_eq;

#[test]
fn a_ref_is_in_the_way_of_what_needs_its_place() {
    let mut names = RefNames::default();
    for name in ["topic", "a/b", "main-2", "x/y/z"] {
        names.add(format!("refs/heads/{name}").as_bytes().as_bstr());
    }
    for (wanted, expected) in [
        ("topic/one", Some("topic")),
        ("topic/one/more", Some("topic")),
        ("a", Some("a/b")),
        ("x/y", Some("x/y/z")),
        ("x", Some("x/y/z")),
        ("topic", None),
        ("topic-1", None),
        ("top", None),
        ("main", None),
        ("a/c", None),
    ] {
        let wanted = format!("refs/heads/{wanted}");
        let existing = names.in_the_way_of(wanted.as_bytes().as_bstr());
        assert_eq!(
            existing.map(|name| name.to_string()),
            expected.map(|name| format!("refs/heads/{name}")),
            "{wanted}",
        );
    }
}
