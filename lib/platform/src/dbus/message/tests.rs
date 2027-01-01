use super::{Call, Kind, Malformed, Message, take_message};
use crate::dbus::{Body, Value};
use pretty_assertions::assert_eq;

const CALL: Call = Call {
    destination: "org.example.Service",
    path: "/org/example",
    interface: "org.example.Interface",
    member: "Open",
};

fn message(values: Vec<Value>) -> Message {
    Message {
        kind: Kind::Call,
        path: "/org/example".to_owned(),
        member: "Open".to_owned(),
        error_name: String::new(),
        reply_serial: None,
        values,
    }
}

fn encoded() -> Vec<u8> {
    CALL.encode(7, &Body::new().text("link"), 0)
}

/// A return as `dbus-daemon` sends it for the serial 1, in big-endian order.
const RETURN: &[u8] = b"B\x02\x01\x01\x00\x00\x00\x09\x00\x00\x00\x01\x00\x00\x00\x0f\
    \x05\x01u\x00\x00\x00\x00\x01\x08\x01g\x00\x01s\x00\x00\
    \x00\x00\x00\x04:1.5\x00";

#[test]
fn a_call_is_read_back() {
    let bytes = encoded();
    let (read, rest) = take_message(&bytes).unwrap().unwrap();
    assert_eq!(read, message(vec![Value::Text("link".to_owned())]));
    assert_eq!(rest, []);
}

/// The bus closes the connection if the header is silent about a file, or if it names one
/// that did not come.
#[test]
fn a_call_says_how_many_files_come_with_it() {
    let count_of_files = b"\x09\x01u\x00\x02\x00\x00\x00";
    let has_count = |bytes: &[u8]| bytes.windows(8).any(|window| window == count_of_files);
    assert!(has_count(&CALL.encode(1, &Body::new(), 2)));
    let key_of_the_field = b"\x09\x01u\x00";
    let bytes = encoded();
    assert!(!bytes.windows(4).any(|window| window == key_of_the_field));
}

#[test]
fn a_return_names_the_call_that_it_answers() {
    let (read, rest) = take_message(RETURN).unwrap().unwrap();
    let expected = Message {
        kind: Kind::Return,
        path: String::new(),
        member: String::new(),
        error_name: String::new(),
        reply_serial: Some(1),
        values: vec![Value::Text(":1.5".to_owned())],
    };
    assert_eq!((read, rest), (expected, &[][..]));
}

#[test]
fn messages_are_taken_one_after_the_other() {
    let empty = CALL.encode(8, &Body::new(), 0);
    let both = [encoded(), empty.clone()].concat();
    let (_, rest) = take_message(&both).unwrap().unwrap();
    assert_eq!(rest, empty);
    let (second, rest) = take_message(rest).unwrap().unwrap();
    assert_eq!((second, rest), (message(Vec::new()), &[][..]));
}

#[test]
fn a_message_that_is_still_arriving_is_waited_for() {
    let bytes = encoded();
    for length in 0..bytes.len() {
        assert_eq!(take_message(&bytes[..length]), Ok(None), "{length} bytes");
    }
}

#[test]
fn a_message_against_the_protocol_is_refused() {
    let broken = |place: usize, byte: u8| {
        let mut bytes = encoded();
        bytes[place] = byte;
        take_message(&bytes).map(drop)
    };
    assert_eq!(broken(0, b'x'), Err(Malformed), "byte order");
    assert_eq!(broken(1, 9), Err(Malformed), "kind");
    assert_eq!(broken(7, 0xff), Err(Malformed), "enormous body");
    assert_eq!(broken(15, 0xff), Err(Malformed), "enormous header");
    assert_eq!(broken(17, 9), Err(Malformed), "signature that runs on");
}
