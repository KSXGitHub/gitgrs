use super::{Reader, Value, take_type};
use crate::{dbus::Body, take::ByteOrder};
use pretty_assertions::assert_eq;

fn read(signature: &str, bytes: &[u8]) -> Option<Vec<Value>> {
    Reader::new(bytes, ByteOrder::Little).values(signature)
}

fn text(text: &str) -> Value {
    Value::Text(text.to_owned())
}

#[test]
fn what_a_body_writes_is_read_back() {
    let body = Body::new()
        .text("abc")
        .texts(&["x", "", "long text"])
        .file()
        .options(&[("ask", "no"), ("token", "t1")]);
    let entry = |key: &str, value: &str| Value::Structure(vec![text(key), text(value)]);
    assert_eq!(body.signature(), "sasha{sv}");
    assert_eq!(
        read(body.signature(), body.bytes()).unwrap(),
        [
            text("abc"),
            Value::Array(vec![text("x"), text(""), text("long text")]),
            Value::OtherNumber,
            Value::Array(vec![entry("ask", "no"), entry("token", "t1")]),
        ],
    );
}

/// The bytes follow the example of the marshalling section of the specification.
#[test]
fn values_are_aligned_to_their_types() {
    let bytes = [
        7, 0, 0, 0, // a byte and its padding
        1, 0, 0, 0, // true
        5, 0, 0, 0, 0, 0, 0, 0, // an unsigned number and its padding
        0, 0, 0, 0, 0, 0, 0xf0, 0x3f, // 1.0
        3, 0, 0, 0, b'f', b'o', b'o', 0, // a text
    ];
    assert_eq!(
        read("ybuds", &bytes).unwrap(),
        [
            Value::Byte(7),
            Value::Boolean(true),
            Value::U32(5),
            Value::OtherNumber,
            text("foo"),
        ],
    );
}

#[test]
fn big_endian_numbers_are_read() {
    let values = Reader::new(&[0, 0, 1, 2], ByteOrder::Big).values("u");
    assert_eq!(values.unwrap(), [Value::U32(258)]);
}

#[test]
fn numbers_below_zero_are_read() {
    let minus_two = [0xfe, 0xff, 0xff, 0xff];
    assert_eq!(read("i", &minus_two).unwrap(), [Value::I32(-2)]);
}

#[test]
fn a_variant_is_the_value_in_it() {
    let bytes = [1, b'v', 0, 1, b'u', 0, 0, 0, 9, 0, 0, 0];
    assert_eq!(read("v", &bytes).unwrap(), [Value::U32(9)]);
}

#[test]
fn an_empty_array_still_pads_to_its_elements() {
    let bytes = [0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0];
    assert_eq!(
        read("a{sv}u", &bytes).unwrap(),
        [Value::Array(Vec::new()), Value::U32(3)],
    );
}

#[test]
fn elements_of_every_size_are_read() {
    let bytes = [
        2, 0, 0, 0, 7, 8, 0, 0, // two bytes and the padding of the next length
        2, 0, 0, 0, 1, 0, 0, 0, // a short number and the padding of the next length
        8, 0, 0, 0, 1, b'u', 0, 0, 9, 0, 0, 0, // a variant and the padding in it
    ];
    let pair = Value::Array(vec![Value::Byte(7), Value::Byte(8)]);
    let short = Value::Array(vec![Value::OtherNumber]);
    let variant = Value::Array(vec![Value::U32(9)]);
    assert_eq!(read("ayanav", &bytes).unwrap(), [pair, short, variant]);
}

#[test]
fn a_truncated_message_is_declined() {
    let body = Body::new().text("abc").options(&[("ask", "no")]);
    for length in 0..body.bytes().len() {
        let read = read(body.signature(), &body.bytes()[..length]);
        assert_eq!(read, None, "{length} bytes");
    }
}

#[test]
fn malformed_values_are_declined() {
    assert_eq!(
        read("s", &[1, 0, 0, 0, 0xff, 0]),
        None,
        "text that is not UTF-8",
    );
    assert_eq!(
        read("v", &[2, b'u', b'u', 0, 1, 0, 0, 0]),
        None,
        "a variant of two values",
    );
    assert_eq!(
        read("au", &[2, 0, 0, 0, 1, 0, 0, 0]),
        None,
        "a length between elements",
    );
    assert_eq!(read("z", &[0; 8]), None, "an unknown type");
    assert_eq!(read("a", &[0; 8]), None, "an array of nothing");
}

/// The specification forbids it, and it takes no bytes.
#[test]
fn an_empty_structure_is_declined() {
    let eight_bytes = [8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(read("a()", &eight_bytes), None);
    assert_eq!(read("a{}", &eight_bytes), None);
    assert_eq!(read("()", &[0; 8]), None);
}

#[test]
fn bottomless_nesting_is_declined() {
    let variants = [1, b'v', 0].repeat(1000);
    assert_eq!(read("v", &variants), None);
    assert_eq!(read(&"(".repeat(200), &[0; 8]), None);
}

#[test]
fn a_complete_type_is_taken_off_a_signature() {
    let take = |signature: &'static str| {
        let (first, rest) = take_type(signature.as_bytes())?;
        Some((
            str::from_utf8(first).unwrap(),
            str::from_utf8(rest).unwrap(),
        ))
    };
    assert_eq!(take("su"), Some(("s", "u")));
    assert_eq!(take("a{s(ii)}u"), Some(("a{s(ii)}", "u")));
    assert_eq!(take("aau"), Some(("aau", "")));
    assert_eq!([")", "(i", "a", ""].map(take), [None; 4]);
}
