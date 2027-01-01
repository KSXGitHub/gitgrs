use super::{Call, Extent, Kind, Malformed, Message, Signal, read_message};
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
        sender: String::new(),
        path: "/org/example".to_owned(),
        interface: "org.example.Interface".to_owned(),
        member: "Open".to_owned(),
        error_name: String::new(),
        reply_serial: None,
        values,
    }
}

fn encoded() -> Vec<u8> {
    CALL.encode(7, &Body::new().text("link"), 0)
}

/// Take a message that has arrived whole off the input.
fn take_message(input: &[u8]) -> (Option<Message>, &[u8]) {
    let extent = Extent::of(input).unwrap().unwrap();
    let (bytes, rest) = input.split_at_checked(extent.whole).unwrap();
    (read_message(bytes, extent), rest)
}

/// A return as `dbus-daemon` sends it for the serial 1, in big-endian order.
const RETURN: &[u8] = b"B\x02\x01\x01\x00\x00\x00\x09\x00\x00\x00\x01\x00\x00\x00\x0f\
    \x05\x01u\x00\x00\x00\x00\x01\x08\x01g\x00\x01s\x00\x00\
    \x00\x00\x00\x04:1.5\x00";

#[test]
fn a_call_is_read_back() {
    let bytes = encoded();
    let read = message(vec![Value::Text("link".to_owned())]);
    assert_eq!(take_message(&bytes), (Some(read), &[][..]));
}

/// The bus closes the connection if the header is silent about a file, or if it names one
/// that did not come.
#[test]
fn a_call_says_how_many_files_come_with_it() {
    let count_of_files = b"\x09\x01u\x00\x02\x00\x00\x00";
    let has_count = |bytes: &[u8]| bytes.array_windows().any(|window| window == count_of_files);
    assert!(has_count(&CALL.encode(1, &Body::new(), 2)));
    let key_of_the_field = b"\x09\x01u\x00";
    let bytes = encoded();
    assert!(
        !bytes
            .array_windows()
            .any(|window| window == key_of_the_field)
    );
}

#[test]
fn a_return_names_the_call_that_it_answers() {
    let expected = Message {
        kind: Kind::Return,
        sender: String::new(),
        path: String::new(),
        interface: String::new(),
        member: String::new(),
        error_name: String::new(),
        reply_serial: Some(1),
        values: vec![Value::Text(":1.5".to_owned())],
    };
    assert_eq!(take_message(RETURN), (Some(expected), &[][..]));
}

#[test]
fn messages_are_taken_one_after_the_other() {
    let empty = CALL.encode(8, &Body::new(), 0);
    let both = [encoded(), empty.clone()].concat();
    let (_, rest) = take_message(&both);
    assert_eq!(rest, empty);
    assert_eq!(take_message(rest), (Some(message(Vec::new())), &[][..]));
}

#[test]
fn the_beginning_of_a_message_says_how_long_it_is() {
    let bytes = encoded();
    for length in 0..bytes.len() {
        let whole = Extent::of(&bytes[..length]).map(|extent| Some(extent?.whole));
        let expected = (length >= 16).then_some(bytes.len());
        assert_eq!(whole, Ok(expected), "{length} bytes");
    }
}

fn with_byte(place: usize, byte: u8) -> Vec<u8> {
    let mut bytes = encoded();
    bytes[place] = byte;
    bytes
}

#[test]
fn a_length_against_the_protocol_is_refused() {
    let extent = |place, byte| Extent::of(&with_byte(place, byte)).map(drop);
    assert_eq!(extent(0, b'x'), Err(Malformed), "byte order");
    assert_eq!(extent(7, 0xff), Err(Malformed), "enormous body");
    assert_eq!(extent(15, 0xff), Err(Malformed), "enormous header");
}

/// The next message is not affected.
#[test]
fn a_message_that_cannot_be_read_is_taken_all_the_same() {
    let broken_text = CALL.encode(7, &Body::new().broken_text(), 0);
    let signature_that_runs_on = with_byte(17, 9);
    for bytes in [with_byte(1, 9), broken_text, signature_that_runs_on] {
        assert_eq!(take_message(&bytes), (None, &[][..]));
    }
}

#[test]
fn a_signal_is_known_by_all_its_names() {
    let signal = Signal {
        sender: ":1.5",
        path: CALL.path,
        interface: CALL.interface,
        member: CALL.member,
    };
    let message = Message {
        kind: Kind::Signal,
        sender: ":1.5".to_owned(),
        ..message(Vec::new())
    };
    assert!(message.is_signal(signal));
    let others = [
        Signal {
            sender: ":1.6",
            ..signal
        },
        Signal {
            path: "/org",
            ..signal
        },
        Signal {
            interface: "org.example",
            ..signal
        },
        Signal {
            member: "Close",
            ..signal
        },
    ];
    for other in others {
        assert!(!message.is_signal(other), "{other:?}");
    }
    let call = Message {
        kind: Kind::Call,
        ..message
    };
    assert!(!call.is_signal(signal));
}
