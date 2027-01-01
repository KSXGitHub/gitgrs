use super::{RequestUrl, target};
use crate::RemoteError;
use pretty_assertions::assert_eq;

const URL: &str = "https://host/a/b.git/info/refs?service=x";

#[test]
fn a_target_may_be_relative() {
    let cases = [
        ("https://other/c", "https://other/c"),
        ("http://other/c", "http://other/c"),
        ("/c/d?e=f", "http://host:80/c/d?e=f"),
        ("c?e=f", "http://host:80/a/b/c?e=f"),
        ("//other/c", "http://other/c"),
        ("/c?d=https://other/", "http://host:80/c?d=https://other/"),
        (
            "c?d=https://other/",
            "http://host:80/a/b/c?d=https://other/",
        ),
    ];
    for (location, expected) in cases {
        let found = target("http://host:80/a/b/info", location);
        assert_eq!(found.expect("a target"), expected, "{location}");
    }
}

#[test]
fn a_target_that_gives_the_encryption_up_is_refused() {
    let reason_of = |location| match target(URL, location) {
        Err(RemoteError::Redirect { reason, .. }) => reason,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        reason_of("http://host/a"),
        "it leaves the encrypted connection",
    );
    assert_eq!(
        reason_of("file://host/etc/passwd"),
        "only HTTP and HTTPS are followed",
    );
    assert_eq!(reason_of("https://ho st/"), "the target is not a URL");
}

#[test]
fn the_repository_is_where_the_request_for_its_refs_ended() {
    let suffix = "/info/refs?service=x";
    let asked = |base| RequestUrl { whole: URL, base };
    let moved = asked("https://host/a/b.git/").base_after(&format!("https://new/b{suffix}"));
    assert_eq!(moved.expect("a base"), "https://new/b");
    let error = asked("https://host/a/b.git").base_after("https://new/login");
    assert!(
        matches!(error, Err(RemoteError::Redirect { .. })),
        "{error:?}",
    );
}
