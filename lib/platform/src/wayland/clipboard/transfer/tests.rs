use super::{BYTES_PER_TURN, Incoming, Outgoing, never_wait};
use crate::clipboard::{MOST_BYTES, Paste, Pasted, TextTarget};
use pretty_assertions::assert_eq;
use rustix::fs::{OFlags, fcntl_getfl};
use std::{
    io::{Read, Write, pipe},
    thread,
};

fn incoming(target: TextTarget) -> (Incoming, std::io::PipeWriter) {
    let (reader, writer) = pipe().unwrap();
    let incoming = Incoming::new(reader, target, Paste::Clipboard).unwrap();
    (incoming, writer)
}

fn pasted(text: &str) -> Option<Pasted> {
    Some(Pasted {
        paste: Paste::Clipboard,
        text: text.to_owned(),
    })
}

#[test]
fn a_text_is_complete_when_its_pipe_closes() {
    let (mut incoming, mut writer) = incoming(TextTarget::Utf8String);
    assert_eq!(incoming.advance(), None, "nobody has written yet");
    writer.write_all("ti".as_bytes()).unwrap();
    assert_eq!(incoming.advance(), None);
    writer.write_all("ếng".as_bytes()).unwrap();
    drop(writer);
    assert!(!incoming.is_done());
    assert_eq!(incoming.advance(), pasted("tiếng"));
    assert!(incoming.is_done());
}

#[test]
fn a_transfer_without_progress_keeps_its_time() {
    let (mut incoming, mut writer) = incoming(TextTarget::Latin1);
    let start = incoming.moved();
    incoming.advance();
    assert_eq!(incoming.moved(), start);
    writer.write_all(&[0xe9]).unwrap();
    incoming.advance();
    assert!(incoming.moved() > start);
}

/// A program that never ends would use up the memory.
#[test]
fn a_text_that_is_too_long_is_given_up() {
    let (mut incoming, mut writer) = incoming(TextTarget::Utf8String);
    let source = thread::Builder::new()
        .spawn(move || while writer.write_all(&[b'x'; 65_536]).is_ok() {})
        .unwrap();
    while !incoming.is_done() {
        let before = incoming.bytes.len();
        assert_eq!(incoming.advance(), None);
        assert!(incoming.bytes.len() <= before + 2 * BYTES_PER_TURN);
    }
    assert!(incoming.bytes.len() > MOST_BYTES);
    drop(incoming);
    source.join().unwrap();
}

#[test]
fn a_long_text_goes_out_as_fast_as_it_is_taken() {
    let (mut reader, writer) = pipe().unwrap();
    let text: Vec<u8> = (0..=255).cycle().take(300_000).collect();
    let mut outgoing = Outgoing::new(writer.into(), text.clone().into()).unwrap();
    outgoing.advance();
    assert!(!outgoing.is_done(), "a pipe does not hold so much");
    let moved = outgoing.moved();
    outgoing.advance();
    assert_eq!(outgoing.moved(), moved, "nobody reads");
    let mut received = Vec::new();
    let mut part = [0; 65_536];
    while !outgoing.is_done() {
        let count = reader.read(&mut part).unwrap();
        received.extend(&part[..count]);
        outgoing.advance();
    }
    assert!(outgoing.moved() > moved, "somebody has read");
    drop(outgoing);
    reader.read_to_end(&mut received).unwrap();
    assert!(received == text);
}

#[test]
fn a_program_that_stops_reading_ends_the_transfer() {
    let (reader, writer) = pipe().unwrap();
    let mut outgoing = Outgoing::new(writer.into(), vec![0; 300_000].into()).unwrap();
    outgoing.advance();
    drop(reader);
    outgoing.advance();
    assert!(outgoing.is_done());
}

/// The other program may have set the pipe up like this already, for both of them.
#[test]
fn a_pipe_that_never_waits_stays_so() {
    let (reader, writer) = pipe().unwrap();
    never_wait(&writer).unwrap();
    let outgoing = Outgoing::new(writer.into(), vec![0; 10].into()).unwrap();
    let (pipe, _) = outgoing.source();
    assert!(fcntl_getfl(pipe).unwrap().contains(OFlags::NONBLOCK));
    never_wait(&reader).unwrap();
    let incoming = Incoming::new(reader, TextTarget::Utf8String, Paste::Clipboard).unwrap();
    let (pipe, _) = incoming.source();
    assert!(fcntl_getfl(pipe).unwrap().contains(OFlags::NONBLOCK));
}
