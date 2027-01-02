//! Messages that are not in UTF-8, and the names in their commits.

use super::{amend, request, run, stage};
use crate::{
    Destination, cherry_pick, initial_message,
    testing::{new_fixture, open, revision},
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

const LATIN: [&str; 3] = ["config", "i18n.commitEncoding", "ISO-8859-1"];
const ZOE: &str = "--author=Zoë <z@example.com>";

/// The encoding, the author and the committer of the last commit, as git reads them.
fn names(fixture: &Fixture) -> String {
    let format = "--format=%e|%an <%ae>|%cn";
    fixture.git(["log", "-1", "--encoding=UTF-8", format])
}

#[test]
fn amending_keeps_a_name_whatever_the_encoding() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    fixture.git(["commit", "--quiet", "--message=one", ZOE]);
    fixture.git(LATIN);
    run(&fixture, &amend(&fixture, "café")).unwrap();
    let expected = "ISO-8859-1|Zoë <z@example.com>|A U Thor";
    assert_eq!(names(&fixture), expected);
    run(&fixture, &amend(&fixture, "encore")).unwrap();
    assert_eq!(names(&fixture), expected);
    fixture.git(["config", "--unset", "i18n.commitEncoding"]);
    run(&fixture, &amend(&fixture, "text")).unwrap();
    assert_eq!(names(&fixture), "|Zoë <z@example.com>|A U Thor");
}

/// The new commit has the encoding of the picked one, for the name of the author too.
#[test]
fn a_cherry_pick_keeps_a_name_whatever_the_encoding() {
    let fixture = new_fixture();
    fixture.commit_file("a", "1", "first");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    stage(&fixture, "b", "1");
    fixture.git(["commit", "--quiet", "--message=one", ZOE]);
    fixture.git(LATIN);
    run(&fixture, &amend(&fixture, "café")).unwrap();
    fixture.git(["config", "--unset", "i18n.commitEncoding"]);
    fixture.git(["switch", "--quiet", "main"]);
    let commit = revision(&fixture, "other");
    let (head, cancel) = (Destination::Head, Cancel::default());
    cherry_pick(&open(&fixture), commit, &head, &cancel).unwrap();
    assert_eq!(names(&fixture), "ISO-8859-1|Zoë <z@example.com>|A U Thor");
}

/// Git leaves such a name as it is too.
#[test]
fn a_name_that_the_encoding_cannot_hold_stays() {
    let fixture = new_fixture();
    fixture.git(LATIN);
    fixture.git(["config", "user.name", "漢字"]);
    stage(&fixture, "a", "1");
    run(&fixture, &request("text")).unwrap();
    let raw = super::raw(&fixture, "HEAD");
    assert!(raw.contains("author 漢字 <author@example.com> "), "{raw}");
}

#[test]
fn a_template_is_read_in_the_configured_encoding() {
    let fixture = new_fixture();
    fixture.git(LATIN);
    fixture.write("template", b"caf\xe9\n");
    fixture.git(["config", "commit.template", "template"]);
    let initial = initial_message(&open(&fixture), None, &Cancel::default()).unwrap();
    assert_eq!(initial.text, "café\n");
    stage(&fixture, "a", "1");
    run(&fixture, &request(&initial.text)).unwrap();
    let message = fixture.git(["log", "-1", "--encoding=UTF-8", "--format=%e|%B"]);
    assert_eq!(message.trim_end(), "ISO-8859-1|café");
}

/// Git reads such bytes as Latin-1 too, in the message of a commit.
#[test]
fn a_template_in_an_encoding_that_nothing_names_is_readable() {
    let fixture = new_fixture();
    fixture.write("template", b"caf\xe9\n");
    fixture.git(["config", "commit.template", "template"]);
    let initial = initial_message(&open(&fixture), None, &Cancel::default()).unwrap();
    assert_eq!(initial.text, "café\n");
}
