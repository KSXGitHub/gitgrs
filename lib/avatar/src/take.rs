//! Pieces that the parsers are built from. Each is offered a text and either consumes a
//! prefix and hands back the remainder, or declines.

pub(crate) fn take_char(input: &str) -> Option<(char, &str)> {
    let first = input.chars().next()?;
    Some((first, input.strip_prefix(first)?))
}

/// The longest run of characters that `is_part` accepts, which has to have one.
pub(crate) fn take_while(input: &str, is_part: impl Fn(char) -> bool) -> Option<(&str, &str)> {
    let end = input.find(|letter| !is_part(letter)).unwrap_or(input.len());
    input
        .split_at_checked(end)
        .filter(|(taken, _)| !taken.is_empty())
}

pub(crate) fn take_number(input: &str) -> Option<(u64, &str)> {
    let (digits, rest) = take_while(input, |letter| letter.is_ascii_digit())?;
    Some((digits.parse().ok()?, rest))
}
