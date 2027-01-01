use std::ops::Range;

/// The part of each line that the other does not share, leaving out what they begin and
/// end with. `None` if the lines have too little in common for that to tell anything.
#[must_use]
pub fn changed_part(old: &str, new: &str) -> Option<(Range<usize>, Range<usize>)> {
    let start = shared(old.chars(), new.chars());
    let (old_rest, new_rest) = (old.get(start..)?, new.get(start..)?);
    let end = shared(old_rest.chars().rev(), new_rest.chars().rev());
    let part = |line: &str| start..line.len().saturating_sub(end);
    let (old_part, new_part) = (part(old), part(new));
    let longest = old_part.len().max(new_part.len());
    let common = start.saturating_add(end);
    (common > longest).then_some((old_part, new_part))
}

/// How many bytes the characters take that both begin with.
fn shared(old: impl Iterator<Item = char>, new: impl Iterator<Item = char>) -> usize {
    old.zip(new)
        .take_while(|(old, new)| old == new)
        .map(|(character, _)| character.len_utf8())
        .sum()
}

#[cfg(test)]
mod tests;
