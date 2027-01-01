use std::ops::Range;

/// The part of each line that the other does not share, leaving out what they begin and
/// end with. `None` if the lines have too little in common for that to tell anything.
#[must_use]
pub fn changed_part(old: &str, new: &str) -> Option<(Range<usize>, Range<usize>)> {
    let start = shared_start(old.as_bytes(), new.as_bytes());
    let start = old.floor_char_boundary(start);
    let (old_rest, new_rest) = (old.get(start..)?, new.get(start..)?);
    let end = shared_end(old_rest.as_bytes(), new_rest.as_bytes());
    let part = |line: &str| start..line.ceil_char_boundary(line.len().saturating_sub(end));
    let (old_part, new_part) = (part(old), part(new));
    let longest = old_part.len().max(new_part.len());
    let common = old.len().saturating_sub(old_part.len());
    (common > longest).then_some((old_part, new_part))
}

/// How many bytes are compared at once. One after another takes too long for a line of a
/// megabyte.
const BLOCK: usize = 64;

/// How many bytes both begin with.
fn shared_start(old: &[u8], new: &[u8]) -> usize {
    let (old_blocks, _) = old.as_chunks::<BLOCK>();
    let (new_blocks, _) = new.as_chunks::<BLOCK>();
    let blocks = shared(old_blocks, new_blocks).saturating_mul(BLOCK);
    let (old, new) = (old.iter().skip(blocks), new.iter().skip(blocks));
    blocks.saturating_add(shared(old, new))
}

/// How many bytes both end with.
fn shared_end(old: &[u8], new: &[u8]) -> usize {
    let (_, old_blocks) = old.as_rchunks::<BLOCK>();
    let (_, new_blocks) = new.as_rchunks::<BLOCK>();
    let blocks = shared(old_blocks.iter().rev(), new_blocks.iter().rev()).saturating_mul(BLOCK);
    let (old, new) = (old.iter().rev().skip(blocks), new.iter().rev().skip(blocks));
    blocks.saturating_add(shared(old, new))
}

/// How many items both begin with.
fn shared<Item: PartialEq>(
    old: impl IntoIterator<Item = Item>,
    new: impl IntoIterator<Item = Item>,
) -> usize {
    let pairs = old.into_iter().zip(new);
    pairs.take_while(|(old, new)| old == new).count()
}

#[cfg(test)]
mod tests;
