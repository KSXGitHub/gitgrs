use crate::{keyboard::IgnoreProblems, panics::caught};
use kbvm::{lookup::LookupTable, xkb::Context};
use std::{
    fs::File,
    os::{fd::OwnedFd, unix::fs::FileExt},
};

#[cfg(test)]
mod tests;

/// The longest keymap that is read. Those of a desktop have about 64 KiB.
const MOST_BYTES: u32 = 8 * 1024 * 1024;

/// Read the keymap that a compositor sends. `None` if it cannot be read.
///
/// The compositor means it to be mapped. Reading takes no mapping, and a file that is cut
/// short meanwhile does no harm.
pub(super) fn read_keymap(descriptor: OwnedFd, size: u32) -> Option<LookupTable> {
    let length = usize::try_from(size.min(MOST_BYTES)).ok()?;
    let mut text = vec![0; length];
    let read = read_from_start(&descriptor.into(), &mut text);
    text.truncate(read);
    // The size counts the zero that ends a C string.
    let end = text.iter().position(|byte| *byte == 0);
    text.truncate(end.unwrap_or(read));
    // A keymap that the library does not expect could make it panic.
    caught(|| parse(&text)).ok().flatten()
}

fn parse(text: &[u8]) -> Option<LookupTable> {
    let context = Context::builder().build();
    let keymap = context.keymap_from_bytes(IgnoreProblems, None, text).ok()?;
    Some(keymap.to_builder().build_lookup_table())
}

/// Returns how many bytes there are.
fn read_from_start(file: &File, mut buffer: &mut [u8]) -> usize {
    let mut read = 0_usize;
    while !buffer.is_empty() {
        let count = match file.read_at(buffer, read as u64) {
            Ok(0) | Err(_) => break,
            Ok(count) => count,
        };
        read = read.saturating_add(count);
        buffer = buffer.get_mut(count..).unwrap_or_default();
    }
    read
}
