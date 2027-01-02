use super::{repaired, without_parents};
use bstr::{BStr, ByteSlice};
use gix::{hash::Kind, objs::CommitRef};
use pretty_assertions::assert_eq;

const TREE: &str = "tree 4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const PARENT: &str = "parent 4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const SOUND: &str = "C D <c@d> 1600000000 +0700";

/// What a commit says in place of an author, after the repair.
fn repaired_author(author: &str) -> String {
    let commit = format!("{TREE}\nauthor {author}\ncommitter {SOUND}\n\nOdd\n");
    let repaired = repaired(commit.as_bytes()).unwrap_or_else(|| panic!("{author}"));
    let commit = CommitRef::from_bytes(&repaired, Kind::Sha1).expect("the library reads it");
    assert_eq!(commit.committer, SOUND);
    assert_eq!(commit.message, "Odd\n");
    commit.author.to_string()
}

#[test]
fn an_odd_signature_keeps_what_can_be_made_out() {
    let expected = [
        ("A B <a@b 1600000000 +0700", "A B <a@b> 1600000000 +0700"),
        ("A B a@b> 1600000000 +0700", "A B <a@b> 1600000000 +0700"),
        ("A B a@b 1600000000 +0700", "A B <a@b> 1600000000 +0700"),
        ("A B 1600000000 +0700", "A B <> 1600000000 +0700"),
        ("A B <a@b> yesterday +0700", "A B <a@b> 0 +0700"),
        ("A B <a@b> 1600000000 UTC", "A B <a@b> 1600000000 +0000"),
        ("A B <a@b> 1600000000 -03:30", "A B <a@b> 1600000000 -0330"),
        ("A B <a@b> 1600000000 +5:30", "A B <a@b> 1600000000 +0530"),
        (
            "A B <a@b> 1600000000 +0700 (ICT)",
            "A B <a@b> 1600000000 +0700",
        ),
        ("A B <a@b>", "A B <a@b> 0 +0000"),
        ("A B", "A B <> 0 +0000"),
    ];
    for (odd, repaired) in expected {
        assert_eq!(repaired_author(odd), repaired, "{odd}");
    }
}

#[test]
fn only_a_commit_that_the_library_cannot_read_is_repaired() {
    let sound = format!("{TREE}\n{PARENT}\nauthor {SOUND}\ncommitter {SOUND}\n\nMessage\n");
    assert_eq!(repaired(sound.as_bytes()), None);
    let lines = [
        TREE,
        PARENT,
        PARENT,
        "author A B",
        "committer C D",
        "encoding latin1",
        "gpgsig one",
        " author two",
        "",
        "author A B",
        "",
        "committer C D",
    ];
    let odd = lines.join("\n");
    let expected = odd
        .replacen("author A B", "author A B <> 0 +0000", 1)
        .replacen("committer C D", "committer C D <> 0 +0000", 1);
    let repaired = repaired(odd.as_bytes()).expect("it needs a repair");
    assert_eq!(repaired.as_bstr(), BStr::new(&expected));
}

#[test]
fn a_commit_without_a_message_or_without_signatures_can_be_read() {
    let signatures = format!("author {SOUND}\ncommitter {SOUND}\n");
    let headers = [
        format!("{TREE}\n{signatures}"),
        format!("{TREE}\n{PARENT}\n\nMessage"),
        format!("{TREE}\n"),
        TREE.to_owned(),
    ];
    for header in headers {
        let repaired = repaired(header.as_bytes()).expect("it needs a repair");
        let read = CommitRef::from_bytes(&repaired, Kind::Sha1);
        assert!(read.is_ok(), "{header:?} became {:?}", repaired.as_bstr());
    }
}

#[test]
fn the_parents_are_left_out_of_the_header_but_not_of_the_message() {
    let commit = format!("{TREE}\n{PARENT}\n{PARENT}\nauthor A\n\nSubject\n\n{PARENT}\n");
    let expected = format!("{TREE}\nauthor A\n\nSubject\n\n{PARENT}\n");
    let commit = without_parents(commit.as_bytes());
    assert_eq!(commit.as_bstr(), BStr::new(&expected));
    let header_alone = format!("{TREE}\n{PARENT}\n");
    let commit = without_parents(header_alone.as_bytes());
    assert_eq!(commit.as_bstr(), format!("{TREE}\n").as_str());
}
