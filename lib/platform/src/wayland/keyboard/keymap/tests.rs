use super::read_keymap;
use crate::keyboard::fixture::LAYOUTS;
use kbvm::{GroupIndex, Keycode, ModifierMask, syms};
use pretty_assertions::assert_eq;
use std::{
    fs::File,
    io::{Write, pipe},
};
use tempfile::tempfile;

fn file(bytes: &[u8]) -> File {
    let mut file = tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file
}

fn size(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap()
}

/// A file may be larger than the keymap, and the size counts the zero at the end.
#[test]
fn a_keymap_ends_at_its_first_zero() {
    let mut bytes = LAYOUTS.as_bytes().to_vec();
    bytes.extend(b"\0garbage");
    let layouts = read_keymap(file(&bytes).into(), size(&bytes)).unwrap();
    let key = Keycode::from_x11(38);
    let mut keysyms = layouts
        .lookup(GroupIndex(0), ModifierMask::NONE, key)
        .into_iter();
    assert_eq!(keysyms.next().unwrap().keysym(), syms::a);
}

/// A size beyond the end of the file would end a program that maps it.
#[test]
fn a_size_that_is_wrong_does_no_harm() {
    let bytes = LAYOUTS.as_bytes();
    assert!(read_keymap(file(bytes).into(), u32::MAX).is_some());
    assert!(read_keymap(file(bytes).into(), 0).is_none());
    assert!(read_keymap(file(bytes).into(), size(bytes) / 2).is_none());
}

/// A pipe without a writer would keep a program waiting that reads it.
#[test]
fn a_pipe_is_no_keymap() {
    let (reader, _writer) = pipe().unwrap();
    assert!(read_keymap(reader.into(), 100).is_none());
}

/// Those of a desktop have about 64 KiB, and may grow.
#[test]
fn a_keymap_may_be_long() {
    let mut bytes = b"// a comment of 32 bytes in all\n".repeat(64 * 1024);
    bytes.extend(LAYOUTS.as_bytes());
    assert!(read_keymap(file(&bytes).into(), size(&bytes)).is_some());
}
