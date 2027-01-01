use std::{
    ffi::{OsStr, OsString},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};

/// The path that an argument names. File managers write it as a `file` URI.
pub(crate) fn path_of(argument: &OsStr) -> PathBuf {
    match take_origin(argument.as_bytes()) {
        Some(path) => OsString::from_vec(decode(path)).into(),
        None => argument.into(),
    }
}

/// Returns what follows the scheme and this computer.
fn take_origin(input: &[u8]) -> Option<&[u8]> {
    let input = input.strip_prefix(b"file://")?;
    let input = input.strip_prefix(b"localhost").unwrap_or(input);
    input.starts_with(b"/").then_some(input)
}

fn decode(mut input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(input.len());
    while let Some((&first, rest)) = input.split_first() {
        let (byte, rest) = take_escape(input).unwrap_or((first, rest));
        output.push(byte);
        input = rest;
    }
    output
}

/// Take a byte that is written as `%` and two digits.
fn take_escape(input: &[u8]) -> Option<(u8, &[u8])> {
    let (digits, rest) = input.strip_prefix(b"%")?.split_at_checked(2)?;
    let digits = str::from_utf8(digits).ok()?;
    let is_hex = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    let byte = u8::from_str_radix(digits, 16).ok()?;
    is_hex.then_some((byte, rest))
}

#[cfg(test)]
mod tests;
