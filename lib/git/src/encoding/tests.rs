use super::decode;
use bstr::BStr;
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
