use super::path_of;
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

#[test]
fn a_uri_is_a_way_to_write_a_path() {
    for (argument, path) in [
        ("file:///home/me/a%20b", "/home/me/a b"),
        ("file://localhost/a%25%2f%C3%A9", "/a%/é"),
        ("file:///100%", "/100%"),
        ("file:///%+1%g0", "/%+1%g0"),
        ("file:///a+b", "/a+b"),
    ] {
        assert_eq!(path_of(argument.as_ref()), Path::new(path), "{argument}");
    }
}

#[test]
fn any_other_argument_is_a_path_already() {
    for argument in ["a%20b", "file:a", "file://server/share", "https://a/b", ""] {
        assert_eq!(path_of(argument.as_ref()), Path::new(argument));
    }
}

#[test]
fn a_path_need_not_be_text() {
    let path = path_of("file:///%ff".as_ref());
    assert_eq!(path.as_os_str(), OsStr::from_bytes(b"/\xff"));
}
