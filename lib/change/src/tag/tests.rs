use super::{create_tag, delete_tag, rename_tag};
use crate::{
    ChangeError,
    testing::{new_fixture, open, revision},
};
use gitgrs_fixture::Fixture;
use gitgrs_git::TagName;
use pretty_assertions::assert_eq;

fn tag(name: &str) -> TagName {
    TagName::new(name).unwrap()
}

fn tagged(message: &str) -> Fixture {
    let fixture = new_fixture();
    fixture.commit("first");
    let commit = revision(&fixture, "HEAD");
    create_tag(&open(&fixture), &tag("v1"), commit, message).unwrap();
    fixture
}

fn object(fixture: &Fixture, name: &str) -> String {
    let content = fixture.git(["cat-file", "-p", name]);
    fixture.git(["fsck", "--strict"]);
    content
}

#[test]
fn a_tag_without_a_message_is_the_commit_itself() {
    let fixture = tagged(" \n\t\n");
    assert_eq!(fixture.git(["cat-file", "-t", "v1"]), "commit");
    assert_eq!(revision(&fixture, "v1"), revision(&fixture, "main"));
}

#[test]
fn a_message_makes_an_annotated_tag_and_is_tidied() {
    let fixture = tagged("\n\nVersion 1  \n\n\n# kept");
    let commit = revision(&fixture, "main");
    let content = object(&fixture, "v1");
    let (header, message) = content.split_once("\n\n").unwrap();
    assert!(
        header.starts_with(&format!(
            "object {commit}\ntype commit\ntag v1\ntagger A U Thor <author@example.com> "
        )),
        "{header}",
    );
    assert_eq!(message, "Version 1\n\n# kept");
}

#[test]
fn an_annotated_tag_needs_an_identity() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["config", "user.email", ""]);
    let commit = revision(&fixture, "HEAD");
    let outcome = create_tag(&open(&fixture), &tag("v1"), commit, "text");
    assert!(matches!(outcome, Err(ChangeError::MissingIdentity(_))));
    create_tag(&open(&fixture), &tag("v1"), commit, "").unwrap();
}

#[test]
fn a_tag_is_never_replaced() {
    let fixture = tagged("");
    let commit = revision(&fixture, "HEAD");
    let outcome = create_tag(&open(&fixture), &tag("v1"), commit, "");
    assert!(matches!(outcome, Err(ChangeError::TagExists(name)) if name == tag("v1")));
    fixture.git(["tag", "v2"]);
    let outcome = rename_tag(&open(&fixture), &tag("v2"), &tag("v1"));
    assert!(matches!(outcome, Err(ChangeError::TagExists(_))));
    let outcome = create_tag(&open(&fixture), &tag("v1/a"), commit, "");
    assert!(matches!(outcome, Err(ChangeError::RefInTheWay { .. })));
}

#[test]
fn a_renamed_tag_is_the_same_object() {
    let fixture = tagged("text");
    let old = object(&fixture, "v1");
    rename_tag(&open(&fixture), &tag("v1"), &tag("v1/final")).unwrap();
    assert_eq!(fixture.git(["tag", "--list"]), "v1/final");
    assert_eq!(fixture.git(["cat-file", "-p", "v1/final"]), old);
    assert!(!fixture.join(".git/logs/refs/tags").exists());
}

#[test]
fn a_deleted_tag_is_gone_also_from_the_packed_references() {
    let fixture = tagged("text");
    fixture.git(["pack-refs", "--all"]);
    delete_tag(&open(&fixture), &tag("v1")).unwrap();
    assert_eq!(fixture.git(["tag", "--list"]), "");
    let outcome = delete_tag(&open(&fixture), &tag("v1"));
    assert!(matches!(outcome, Err(ChangeError::NoSuchTag(_))));
    let outcome = rename_tag(&open(&fixture), &tag("v1"), &tag("v2"));
    assert!(matches!(outcome, Err(ChangeError::NoSuchTag(_))));
}
