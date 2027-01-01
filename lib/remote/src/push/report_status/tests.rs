use super::{Report, Verdict, parse_packet_lines};
use crate::RemoteError;
use gitgrs_git::RefName;
use gix::bstr::{BStr, ByteSlice};
use pretty_assertions::assert_eq;

fn parse(lines: &[&str]) -> Result<Report, RemoteError> {
    Report::parse(lines.iter().map(|&line| BStr::new(line)))
}

fn name(name: &str) -> RefName {
    RefName::new(name).expect("a valid name")
}

fn refused(reason: &str) -> Verdict {
    Verdict::Refused(reason.to_owned())
}

#[test]
fn every_ref_gets_the_verdict_that_the_server_gave() {
    let report = parse(&[
        "unpack ok\n",
        "ok refs/heads/a\n",
        "ng refs/heads/b hook declined\n",
        "ok refs/heads/c",
    ]);
    let report = report.expect("a valid report");
    assert_eq!(report.verdict(&name("refs/heads/a")), Verdict::Accepted);
    assert_eq!(
        report.verdict(&name("refs/heads/b")),
        refused("hook declined"),
    );
    assert_eq!(report.verdict(&name("refs/heads/c")), Verdict::Accepted);
    assert_eq!(
        report.verdict(&name("refs/heads/d")),
        refused("it does not say why"),
    );
}

#[test]
fn no_ref_is_updated_without_the_objects() {
    let report = parse(&["unpack disk full", "ok refs/heads/a"]).expect("a valid report");
    assert_eq!(report.verdict(&name("refs/heads/a")), refused("disk full"));
}

#[test]
fn a_line_of_another_form_is_an_error() {
    let broken: [&[&str]; 9] = [
        &[],
        &["unpack"],
        &["ok refs/heads/a"],
        &["unpack ok", "ok"],
        &["unpack ok", "ok "],
        &["unpack ok", "ok refs/heads/a more"],
        &["unpack ok", "ng refs/heads/a"],
        &["unpack ok", "ng  reason"],
        &["unpack ok", "maybe refs/heads/a"],
    ];
    for lines in broken {
        let error = parse(lines).expect_err("not a report");
        assert!(matches!(error, RemoteError::Protocol { .. }), "{error:?}");
    }
}

#[test]
fn lines_are_as_long_as_they_say() {
    let lines = parse_packet_lines(b"0006a\n0004000abcdefg0000").expect("valid lines");
    let expected = ["a\n", "", "bcdefg"].map(BStr::new);
    assert_eq!(lines, expected);
    assert!(parse_packet_lines(b"0000").expect("no lines").is_empty());
}

#[test]
fn lines_that_do_not_add_up_are_an_error() {
    let broken: [&[u8]; 8] = [
        b"",
        b"00",
        b"0006a\n",
        b"0006a",
        b"0003",
        b"+006a\n0000",
        b"zzzz0000",
        b"0000more",
    ];
    for bytes in broken {
        assert!(parse_packet_lines(bytes).is_err(), "{:?}", bytes.as_bstr());
    }
}
