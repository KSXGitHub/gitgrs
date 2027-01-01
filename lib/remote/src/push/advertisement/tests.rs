use super::{Advertised, parse_line};
use gix::{ObjectId, bstr::ByteSlice};
use pretty_assertions::assert_eq;

const ID: &str = "1234567890123456789012345678901234567890";

fn parse(line: &str) -> Option<Advertised<'_>> {
    parse_line(line.as_bytes().as_bstr())
}

#[test]
fn a_line_names_a_ref_and_what_it_points_at() {
    let id = ObjectId::from_hex(ID.as_bytes()).expect("a valid id");
    let expected = Advertised::Ref {
        name: b"refs/heads/main".as_bstr(),
        id,
    };
    for end in ["", "\n", "\0report-status delete-refs\n"] {
        let line = format!("{ID} refs/heads/main{end}");
        assert_eq!(parse(&line).as_ref(), Some(&expected), "{line:?}");
    }
    assert_eq!(parse(&format!("{ID} .have\n")), Some(Advertised::Other(id)));
}

#[test]
fn some_lines_name_no_ref() {
    let zeros = "0".repeat(40);
    for line in [
        format!("{zeros} capabilities^{{}}\0report-status\n"),
        format!("shallow {ID}"),
    ] {
        assert_eq!(parse(&line), Some(Advertised::Nothing), "{line:?}");
    }
}

#[test]
fn a_line_without_an_id_or_a_name_is_broken() {
    let no_name = format!("{ID} ");
    let long = format!("{ID}0 refs/heads/main");
    for line in [
        "",
        "refs/heads/main",
        "123 refs/heads/main",
        ID,
        &no_name,
        &long,
    ] {
        assert_eq!(parse(line), None, "{line:?}");
    }
}
