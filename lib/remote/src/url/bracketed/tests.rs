use super::respell;
use crate::{RemoteError, RemoteUrl};
use bstr::BStr;
use pretty_assertions::assert_eq;

fn respelled(address: &str) -> Option<String> {
    Some(respell(BStr::new(address))?.expect("an exact equivalent"))
}

/// What the parts are is what `git` passes to `ssh`.
#[test]
fn an_address_gets_the_spelling_that_the_library_reads() {
    for (address, expected) in [
        ("[git@host:2222]:/a.git", "ssh://git@host:2222/a.git"),
        ("git@[host:2222]:/a.git", "ssh://git@host:2222/a.git"),
        ("[host:22]:/a b%20c", "ssh://host:22/a%20b%2520c"),
        ("[host:22]:~/a", "ssh://host:22/~/a"),
        ("[host:22]:~me/a", "ssh://host:22/~me/a"),
        ("git@[::1]:/a", "ssh://git@[::1]/a"),
        ("[git@::1]:/a", "ssh://git@[::1]/a"),
        ("[git@host]:a.git", "git@host:a.git"),
        ("git@[host]:a.git", "git@host:a.git"),
        ("[host]:a.git", "host:a.git"),
    ] {
        assert_eq!(respelled(address).as_deref(), Some(expected), "{address}");
        let read = RemoteUrl::parse(address).expect("a URL");
        assert_eq!(read, RemoteUrl::parse(expected).expect("a URL"));
    }
}

#[test]
fn what_has_no_such_brackets_stays() {
    for address in [
        "[::1]:a.git",
        "git@host:a.git",
        "git@host:a[b]:c",
        "/a/[b]:c",
        "./[host:22]:/a",
        "[host:22]:",
        "[host:22]",
        "ssh://git@[::1]:22/a",
        "https://host/[a]:/b",
    ] {
        assert!(respell(BStr::new(address)).is_none(), "{address}");
    }
}

#[test]
fn an_address_without_an_equivalent_is_refused_with_advice() {
    let error = RemoteUrl::parse("[git@example.com:2222]:repo.git").expect_err("ambiguous");
    assert!(
        matches!(error, RemoteError::RelativeAddress { .. }),
        "{error:?}",
    );
    assert_eq!(
        error.to_string(),
        "“[git@example.com:2222]:repo.git” cannot be read. On a server such as GitLab, \
         “ssh://git@example.com:2222/repo.git” is the same, and on any other \
         “ssh://git@example.com:2222/~/repo.git”",
    );
    let error = RemoteUrl::parse("git@[::1]:repo.git").expect_err("ambiguous");
    assert!(
        error.to_string().contains("ssh://git@[::1]/~/repo.git"),
        "{error}",
    );
}
