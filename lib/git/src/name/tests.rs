use crate::{BranchName, InvalidName, RefKind, RefName, RemoteName, RepoPath, TagName};
use bstr::BString;
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

fn ref_name(name: &str) -> RefName {
    RefName::new(name).expect("a valid name")
}

#[test]
fn a_ref_is_classified_by_its_prefix() {
    let cases = [
        ("refs/heads/feature/a", RefKind::Branch, "feature/a"),
        (
            "refs/remotes/origin/main",
            RefKind::RemoteBranch,
            "origin/main",
        ),
        ("refs/tags/v1", RefKind::Tag, "v1"),
        ("refs/stash", RefKind::Stash, "refs/stash"),
        ("refs/notes/commits", RefKind::Other, "refs/notes/commits"),
        ("HEAD", RefKind::Other, "HEAD"),
    ];
    for (name, kind, short) in cases {
        let name = ref_name(name);
        assert_eq!((name.kind(), name.short()), (kind, short.into()));
    }
}

#[test]
fn a_ref_gives_the_branch_or_the_tag_it_names() {
    assert_eq!(ref_name("refs/heads/a").branch(), BranchName::new("a").ok());
    assert_eq!(ref_name("refs/heads/a").tag(), None);
    assert_eq!(ref_name("refs/tags/a").tag(), TagName::new("a").ok());
    assert_eq!(ref_name("refs/tags/a").branch(), None);
}

#[test]
fn an_invalid_name_is_refused() {
    for name in ["", "a b", "a..b", "a/", "-d", "a.lock", "@{1}", "a\u{7}"] {
        assert_eq!(
            BranchName::new(name),
            Err(InvalidName(name.into())),
            "{name:?}",
        );
    }
}

#[test]
fn a_name_need_not_be_utf8() {
    let name = BranchName::new(BString::from(b"caf\xe9".as_slice())).expect("git accepts it");
    assert_eq!(name.to_string(), "caf�");
    let full = name.ref_name().expect("a valid name");
    assert_eq!(full.as_bstr(), &b"refs/heads/caf\xe9"[..]);
}

#[test]
fn a_remote_knows_its_own_tracking_refs() {
    let origin = RemoteName::new("origin").expect("a valid name");
    let branch = BranchName::new("feature/a").expect("a valid name");
    let tracking = origin.tracking_ref(&branch).expect("a valid name");
    assert_eq!(tracking, ref_name("refs/remotes/origin/feature/a"));
    assert_eq!(origin.tracked_branch(&tracking), Some(branch));
    for other in [
        "refs/remotes/origin2/a",
        "refs/remotes/origin",
        "refs/heads/origin/a",
        "refs/remotes/fork/origin/a",
    ] {
        assert_eq!(origin.tracked_branch(&ref_name(other)), None, "{other}");
    }
}

#[test]
fn a_repository_path_splits_off_its_file_name() {
    assert_eq!(RepoPath::from("a/b/c.rs").file_name(), "c.rs");
    assert_eq!(RepoPath::from("c.rs").file_name(), "c.rs");
}

#[test]
fn a_repository_path_keeps_its_bytes() {
    let path = RepoPath::from(b"a/\xff".as_slice());
    assert_eq!(path.as_path(), Path::new(OsStr::from_bytes(b"a/\xff")));
}

#[test]
fn a_path_is_displayed_on_one_line_and_keeps_its_bytes() {
    let path = RepoPath::from(&b"line\nbreak/caf\xE9"[..]);
    assert_eq!(path.to_string(), r"line\nbreak/caf�");
    assert_eq!(*path.as_bstr(), b"line\nbreak/caf\xE9"[..]);
}
