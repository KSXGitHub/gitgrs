use super::{Known, TextEncoding, decode};
use crate::Repository;
use bstr::BStr;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

fn declared(label: &str) -> Option<&BStr> {
    Some(label.into())
}

#[test]
fn a_declared_encoding_is_used() {
    assert_eq!(decode(b"\xc0\xc1", declared("KOI8-R")), "юа");
    assert_eq!(decode(b"\x82\xa0", declared("Shift_JIS")), "あ");
    assert_eq!(decode(b"caf\xe9", declared("ISO-8859-1")), "café");
}

/// The web has no such name for them, or does not know them at all.
#[test]
fn an_encoding_can_have_the_name_that_git_knows() {
    let cases: [(&str, &[u8], &str); 8] = [
        ("CP949", b"\xc7\xd1 \x8c\x63", "한 똠"),
        ("UHC", b"\x8c\x63", "똠"),
        ("cp932", b"\x82\xa0\x87\x40", "あ①"),
        ("CP936", b"\xba\xba", "汉"),
        ("CP950", b"\xba\x7e", "漢"),
        ("eucJP", b"\xb4\xc1", "漢"),
        ("CP850", b"\x82\xab", "é½"),
        ("CP437", b"\x82\xab", "é½"),
    ];
    for (label, bytes, text) in cases {
        assert_eq!(decode(bytes, declared(label)), text, "{label}");
    }
}

#[test]
fn text_is_utf8_unless_it_says_otherwise() {
    assert_eq!(decode("Tiếng Việt".as_bytes(), None), "Tiếng Việt");
}

#[test]
fn an_unknown_label_counts_as_none() {
    assert_eq!(decode("é".as_bytes(), declared("klingon")), "é");
}

#[test]
fn bytes_that_do_not_fit_are_read_as_western() {
    assert_eq!(decode(b"caf\xe9", None), "café");
    assert_eq!(decode(b"\xe9 \xff", declared("UTF-8")), "é ÿ");
}

/// How a file with these bytes is shown.
fn shown(fixture: &Fixture, bytes: &[u8]) -> String {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let encoding = repository.text_encoding(&"dir/file.txt".into(), bytes);
    let encoding = encoding.expect("read the attributes");
    encoding.decode(bytes).into_owned()
}

#[test]
fn a_file_is_utf8_or_western_unless_something_says_otherwise() {
    let fixture = Fixture::new();
    assert_eq!(shown(&fixture, "Tiếng Việt".as_bytes()), "Tiếng Việt");
    assert_eq!(shown(&fixture, b"caf\xe9 cr\xe8me"), "café crème");
}

#[test]
fn a_file_is_in_the_encoding_that_git_lets_a_gui_know() {
    let fixture = Fixture::new();
    fixture.git(["config", "gui.encoding", "KOI8-R"]);
    assert_eq!(shown(&fixture, b"\xc0\xc1"), "юа");
    fixture.write(".gitattributes", "*.txt encoding=Shift_JIS\n");
    assert_eq!(shown(&fixture, b"\x82\xa0"), "あ");
    fixture.write("dir/.gitattributes", "file.txt encoding=ISO-2022-JP\n");
    assert_eq!(shown(&fixture, b"\x1b$B4A;z\x1b(B"), "漢字");
}

/// Git stores UTF-8 for it, but what is older than the attribute is not.
#[test]
fn a_file_that_should_be_stored_as_utf8_is_in_its_own_encoding_otherwise() {
    let fixture = Fixture::new();
    fixture.write(".gitattributes", "*.txt working-tree-encoding=KOI8-R\n");
    assert_eq!(shown(&fixture, b"\xc0\xc1"), "юа");
    assert_eq!(shown(&fixture, "юа".as_bytes()), "юа");
}

/// A line break would be more than one byte.
#[test]
fn an_encoding_that_cannot_be_read_line_by_line_counts_as_none() {
    let fixture = Fixture::new();
    fixture.write(".gitattributes", "*.txt encoding=UTF-16LE\n");
    assert_eq!(shown(&fixture, "é\n".as_bytes()), "é\n");
}

#[test]
fn a_bare_repository_has_the_attributes_of_its_head() {
    let fixture = Fixture::new();
    fixture.commit_file(".gitattributes", "*.txt encoding=KOI8-R\n", "Begin");
    let bare = Fixture::empty_directory();
    let source = fixture.path().display().to_string();
    bare.git(["clone", "--quiet", "--bare", &source, "."]);
    assert_eq!(shown(&bare, b"\xc0\xc1"), "юа");
}

#[test]
fn a_character_that_is_cut_is_left_out() {
    let encoding = TextEncoding {
        declared: Known::named("Shift_JIS".into()),
        fallback: None,
    };
    assert_eq!(encoding.decode_cut(b"\x82\xa0\x82"), "あ");
    assert_eq!(encoding.decode_cut(b"\x82\xa0"), "あ");
    assert_eq!(TextEncoding::default().decode_cut(b"caf\xe9"), "café");
}
