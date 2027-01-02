use crate::Place;
use pretty_assertions::assert_eq;

fn place(host: &str, path: &str) -> Option<Place> {
    Place::new(true, host, None, path)
}

#[test]
fn the_same_repository_has_one_place() {
    let expected = place("github.com", "a/b");
    assert!(expected.is_some());
    for (host, path) in [
        ("GitHub.com", "/a/b"),
        ("github.com", "a/b.git"),
        ("ssh.github.com", "/a/b.git/"),
        ("github.com", "//a//b"),
    ] {
        assert_eq!(place(host, path), expected, "{host} {path}");
    }
    assert_eq!(Place::new(true, "github.com", Some(443), "a/b"), expected);
    assert_ne!(Place::new(true, "github.com", Some(444), "a/b"), expected);
}

#[test]
fn what_is_no_repository_on_a_website_has_no_place() {
    for (host, path) in [
        ("", "a/b"),
        ("example.org/x", "a/b"),
        ("me@example.org", "a/b"),
        ("example.org", "/"),
        ("example.org", "a/../b"),
    ] {
        assert_eq!(place(host, path), None, "{host} {path}");
    }
}

#[test]
fn a_path_is_escaped_in_a_url() {
    let odd = place("example.org", "a b/c?d").expect("a repository");
    assert_eq!(odd.owner_and_name().as_deref(), Some("a%20b/c%3Fd"));
    let nested = place("example.org", "group/below/name").expect("a repository");
    assert_eq!(nested.owner_and_name(), None);
    assert_eq!(nested.full_path(), "group/below/name");
}
