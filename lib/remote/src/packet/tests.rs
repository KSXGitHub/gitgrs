use super::{BandWriter, MOST_BAND_DATA, end_message, read_message, write_line};
use crate::RemoteError;
use gix_transport::packetline::{Channel, PacketLineRef, blocking_io::StreamingPeekableIter};
use pretty_assertions::assert_eq;
use std::io::{self, Read, Write};

fn lines(input: impl Read) -> StreamingPeekableIter<impl Read> {
    StreamingPeekableIter::new(input, &[PacketLineRef::Flush], false)
}

#[test]
fn messages_are_read_as_they_were_written() {
    let mut output = Vec::new();
    write_line(&mut output, "first").expect("write");
    write_line(&mut output, "second").expect("write");
    end_message(&mut output).expect("write");
    write_line(&mut output, "third").expect("write");
    end_message(&mut output).expect("write");
    let mut lines = lines(output.as_slice());
    let first = read_message(&mut lines).expect("read").expect("a message");
    assert_eq!(first, ["first", "second"]);
    let second = read_message(&mut lines).expect("read").expect("a message");
    assert_eq!(second, ["third"]);
    assert_eq!(read_message(&mut lines).expect("the end"), None);
}

#[test]
fn a_client_is_done_when_it_hangs_up_or_has_nothing_to_say() {
    for input in ["0000", "", "00", "0009one\n", "0009one\n0009"] {
        let message = read_message(&mut lines(input.as_bytes()));
        assert_eq!(message.expect("no failure"), None, "{input}");
    }
}

#[test]
fn what_is_not_a_line_is_an_error() {
    let error = read_message(&mut lines(b"some text".as_slice())).expect_err("no length");
    assert!(
        matches!(
            error,
            RemoteError::Protocol { .. } | RemoteError::Connection { .. }
        ),
        "{error:?}",
    );
}

#[test]
fn a_connection_that_fails_is_an_error() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("broken"))
        }
    }
    let error = read_message(&mut lines(Broken)).expect_err("broken");
    assert!(error.to_string().contains("broken"), "{error}");
}

#[test]
fn more_than_a_line_can_hold_is_divided() {
    let data = vec![b'x'; MOST_BAND_DATA + 2];
    let mut output = Vec::new();
    let mut writer = BandWriter {
        output: &mut output,
        band: Channel::Data,
    };
    writer.write_all(&data).expect("write");
    let (first, second) = output
        .split_at_checked(MOST_BAND_DATA + 5)
        .expect("two lines");
    assert_eq!(first[..5], *b"fff0\x01");
    assert_eq!(second, b"0007\x01xx");
}
