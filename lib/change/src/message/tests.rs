use super::{decode, sign_off, subject, tidy_message};
use command_extra::CommandExtra;
use gitgrs_fixture::{Fixture, isolation};
use gitgrs_git::Identity;
use pretty_assertions::assert_eq;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn piped_through_git(arguments: &[&str], input: &str) -> String {
    let directory = Fixture::empty_directory();
    let mut child = Command::new("git")
        .with_current_dir(directory.path())
        .with_args(arguments)
        .with_envs(isolation())
        .with_stdin(Stdio::piped())
        .with_stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn a_message_is_tidied_as_git_does() {
    for text in [
        "",
        " \n\t\r\n",
        "one",
        "\n\n one \t \r\n\n\n \ntwo\n# three\n\n",
        "tab\tin the middle  \nvertical\u{b}\nno-break\u{a0}",
    ] {
        assert_eq!(tidy_message(text), piped_through_git(&["stripspace"], text));
    }
}

#[test]
fn a_nul_never_reaches_git() {
    assert_eq!(tidy_message("a\0b\n\0\n"), "ab\n");
}

fn committer() -> Identity {
    Identity {
        name: "C O Mitter".into(),
        email: "committer@example.com".into(),
    }
}

const TRAILER: &str = "Signed-off-by: C O Mitter <committer@example.com>";

fn signed_off_by_git(message: &str) -> String {
    let once = "--if-exists=addIfDifferent";
    piped_through_git(&["interpret-trailers", once, "--trailer", TRAILER], message)
}

#[test]
fn the_sign_off_joins_trailers_and_starts_a_paragraph_after_anything_else() {
    for message in [
        "subject\n",
        "Fix: subject\n",
        "subject\n\nbody\n",
        "subject\n\nbody: 1\nmore\n",
        "subject\n\nReviewed-by: A\n",
        "subject\n\nReviewed-by: A\n and B\n",
        "subject\n\n one: 1\n",
        "subject\n\n one\nReviewed-by: A\n",
        "subject\n\ntext\nmore\ntext\nSigned-off-by: A <a>\n",
        "subject\n\ntext\nmore\ntext\neven\nSigned-off-by: A <a>\n",
        "subject\n\n(cherry picked from commit 1234)\n",
    ] {
        assert_eq!(sign_off(message, &committer()), signed_off_by_git(message));
    }
}

#[test]
fn a_sign_off_among_the_trailers_is_not_repeated() {
    for trailers in [
        TRAILER.to_owned(),
        TRAILER.to_uppercase(),
        format!("{TRAILER}\nReviewed-by: A"),
        format!("text\n{TRAILER}"),
    ] {
        let message = format!("subject\n\n{trailers}\n");
        assert_eq!(signed_off_by_git(&message), message);
        assert_eq!(sign_off(&message, &committer()), message);
    }
}

#[test]
fn a_sign_off_outside_of_the_trailers_does_not_count() {
    for body in [
        format!("{TRAILER}\n\nmore"),
        format!("the text {TRAILER}"),
        format!("{TRAILER} and more"),
        format!("text\nmore\ntext\neven\nmore\n{TRAILER}"),
    ] {
        let message = format!("subject\n\n{body}\n");
        let signed_off = signed_off_by_git(&message);
        assert_ne!(signed_off, message);
        assert_eq!(sign_off(&message, &committer()), signed_off);
    }
    let subject = format!("{TRAILER}\n");
    let signed_off = signed_off_by_git(&subject);
    assert_eq!(sign_off(&subject, &committer()), signed_off);
}

#[test]
fn the_subject_is_the_first_line() {
    assert_eq!(subject("one\ntwo\n"), "one");
    assert_eq!(subject(""), "");
}

#[test]
fn a_message_is_read_in_its_encoding_or_else_as_far_as_it_makes_sense() {
    assert_eq!(decode(b"\xcf\xcb".into(), Some("KOI8-R".into())), "ок");
    assert_eq!(decode("ок".into(), None), "ок");
    assert_eq!(decode(b"a\xff".into(), None), "aÿ");
    assert_eq!(decode(b"a\xff".into(), Some("no-such".into())), "aÿ");
}
