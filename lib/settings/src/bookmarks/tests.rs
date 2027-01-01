use super::{parse_bookmarks, read_bookmarks};
use crate::Projects;
use pretty_assertions::assert_eq;
use std::os::unix::ffi::OsStrExt;

const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE xbel PUBLIC "+//IDN python.org//DTD XML Bookmark Exchange Language 1.0//EN//XML" "http://www.python.org/topics/xml/dtds/xbel-1.0.dtd">
<xbel version="1.0"
      xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks">
"#;

/// The paths and times of a file with these elements.
fn read(elements: &str) -> Option<Vec<(Vec<u8>, i64)>> {
    let projects: Projects = parse_bookmarks(&format!("{HEADER}{elements}</xbel>\n"))?;
    let projects = projects.by_recency().into_iter();
    let projects = projects.map(|project| {
        let path = project.path.0.as_os_str().as_bytes().to_owned();
        (path, project.opened)
    });
    Some(projects.collect())
}

#[test]
fn bookmarks_become_projects() {
    let found = read(
        r#"  <bookmark href="file:///home/me/one" added="2024-01-01T00:00:00Z" modified="2024-01-01T00:00:00Z" visited="2024-01-02T03:04:05.678901Z">
    <title>file:///home/me/not-this</title>
    <info>
      <metadata owner="http://freedesktop.org">
        <mime:mime-type type="inode/directory"/>
        <bookmark:groups><bookmark:group>gitg</bookmark:group></bookmark:groups>
      </metadata>
    </info>
  </bookmark>
  <bookmark visited='1970-01-01T00:00:09Z' href='file:///home/me/two'/>
  <bookmark href="file:///home/me/three" />
"#,
    );
    let expected = [
        (&b"/home/me/one"[..], 1_704_164_645),
        (b"/home/me/two", 9),
        (b"/home/me/three", 0),
    ];
    assert_eq!(
        found,
        Some(
            expected
                .map(|(path, time)| (path.to_owned(), time))
                .to_vec()
        ),
    );
}

#[test]
fn paths_are_decoded() {
    let decoded = |href: &str| {
        let found = read(&format!(r#"<bookmark href="{href}"/>"#)).expect("well-formed");
        found.into_iter().next().map(|(path, _)| path)
    };
    for (href, path) in [
        ("file:///a%20b", &b"/a b"[..]),
        ("file:///a&amp;b&#39;&#x63;", b"/a&b'c"),
        ("file:///caf%C3%A9", "/café".as_bytes()),
        ("file:///caf%e9", b"/caf\xe9"),
        ("file://localhost/a", b"/a"),
        ("file:///100%", b"/100%"),
        ("file:///a%+1&unknown;", b"/a%+1&unknown;"),
    ] {
        assert_eq!(decoded(href).as_deref(), Some(path), "{href}");
    }
    for href in ["https://example.com/a", "file://elsewhere/a", "a"] {
        assert_eq!(decoded(href), None, "{href}");
    }
}

#[test]
fn what_is_in_a_comment_is_no_bookmark() {
    let found = read(r#"<!-- <bookmark href="file:///a"/> --><!-- > -->"#);
    assert_eq!(found, Some(Vec::new()));
}

#[test]
fn a_file_that_ends_early_is_refused() {
    for elements in [
        r#"<bookmark href="file:///a"#,
        "<bookmark href=>",
        "<!-- ",
        "< >",
    ] {
        assert_eq!(read(elements), None, "{elements}");
    }
}

#[test]
fn only_a_bookmark_is_a_project() {
    let found = read(r#"<folder href="file:///a"><separator href="file:///b"/></folder>"#);
    assert_eq!(found, Some(Vec::new()));
}

#[test]
fn a_file_that_is_missing_is_empty_and_one_that_cannot_be_read_is_an_error() {
    let home = tempfile::tempdir().expect("make a directory");
    let missing = read_bookmarks(&home.path().join("missing"));
    assert_eq!(missing.expect("read nothing"), Projects::default());
    let error = read_bookmarks(home.path()).expect_err("a directory is no file");
    assert_eq!(error.file, home.path());
}
