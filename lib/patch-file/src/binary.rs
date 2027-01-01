use flate2::{Compression, write::ZlibEncoder};
use std::io::{self, Write};

const DIGITS: &[u8; 85] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";

/// How many bytes one line holds.
const LINE: usize = 52;

/// Write the whole content of a file in the way `git apply` reads it.
pub(crate) fn write_literal(output: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    writeln!(output, "literal {}", bytes.len())?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes)?;
    let compressed = encoder.finish()?;
    let (lines, rest) = compressed.as_chunks::<LINE>();
    for line in lines {
        write_line(output, line)?;
    }
    if !rest.is_empty() {
        write_line(output, rest)?;
    }
    writeln!(output)
}

/// Write how many bytes there are, as a letter, and then the bytes in base 85.
fn write_line(output: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let length = bytes.len() as u8;
    let letter = match length {
        ..=26 => b'@'.saturating_add(length),
        _ => b'`'.saturating_add(length.saturating_sub(26)),
    };
    output.write_all(&[letter])?;
    let (groups, rest) = bytes.as_chunks::<4>();
    for group in groups {
        output.write_all(&encode(*group))?;
    }
    if !rest.is_empty() {
        let mut group = [0; 4];
        for (to, from) in group.iter_mut().zip(rest) {
            *to = *from;
        }
        output.write_all(&encode(group))?;
    }
    writeln!(output)
}

fn encode(group: [u8; 4]) -> [u8; 5] {
    let mut number = u32::from_be_bytes(group);
    let mut digits = [0; 5];
    for digit in digits.iter_mut().rev() {
        let value = number.checked_rem(85).unwrap_or_default() as usize;
        *digit = DIGITS.get(value).copied().unwrap_or_default();
        number = number.checked_div(85).unwrap_or_default();
    }
    digits
}

#[cfg(test)]
mod tests;
