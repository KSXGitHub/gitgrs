//! Prefix parsers for binary formats. Each takes a prefix of its input and hands
//! back the rest, or declines.

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ByteOrder {
    Little,
    Big,
}

pub(crate) fn take_bytes(input: &[u8], count: usize) -> Option<(&[u8], &[u8])> {
    input.split_at_checked(count)
}

pub(crate) fn take_array<const COUNT: usize>(input: &[u8]) -> Option<([u8; COUNT], &[u8])> {
    let (bytes, rest) = input.split_first_chunk()?;
    Some((*bytes, rest))
}

pub(crate) fn take_u8(input: &[u8]) -> Option<(u8, &[u8])> {
    let ([byte], rest) = take_array(input)?;
    Some((byte, rest))
}

pub(crate) fn take_u16(input: &[u8], order: ByteOrder) -> Option<(u16, &[u8])> {
    let (bytes, rest) = take_array(input)?;
    let number = match order {
        ByteOrder::Little => u16::from_le_bytes(bytes),
        ByteOrder::Big => u16::from_be_bytes(bytes),
    };
    Some((number, rest))
}

pub(crate) fn take_u32(input: &[u8], order: ByteOrder) -> Option<(u32, &[u8])> {
    let (bytes, rest) = take_array(input)?;
    let number = match order {
        ByteOrder::Little => u32::from_le_bytes(bytes),
        ByteOrder::Big => u32::from_be_bytes(bytes),
    };
    Some((number, rest))
}

/// How many bytes of padding follow `length` bytes when the next value starts at
/// a multiple of `alignment`.
pub(crate) fn padding(length: usize, alignment: usize) -> usize {
    length
        .checked_next_multiple_of(alignment)
        .map_or_default(|padded| padded.saturating_sub(length))
}
