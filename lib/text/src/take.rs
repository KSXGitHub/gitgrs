//! Pieces that the parsers are built from. Each is offered a text and either consumes a
//! prefix and hands back the remainder, or declines.

/// Up to `longest` digits.
pub(crate) fn take_digits(input: &str, longest: usize) -> Option<(&str, &str)> {
    let count = input
        .bytes()
        .take(longest)
        .take_while(u8::is_ascii_digit)
        .count();
    if count == 0 {
        return None;
    }
    input.split_at_checked(count)
}

/// A number of exactly `count` digits.
pub(crate) fn take_number(input: &str, count: usize) -> Option<(i32, &str)> {
    let (digits, rest) = take_digits(input, count)?;
    if digits.len() != count {
        return None;
    }
    Some((digits.parse().ok()?, rest))
}

pub(crate) fn take_any<'text>(input: &'text str, choices: &[char]) -> Option<(char, &'text str)> {
    let first = input
        .chars()
        .next()
        .filter(|first| choices.contains(first))?;
    Some((first, input.strip_prefix(first)?))
}

/// The longest run of characters that `is_part` accepts, which has to have one.
pub(crate) fn take_while(input: &str, is_part: impl Fn(char) -> bool) -> Option<(&str, &str)> {
    let end = input.find(|letter| !is_part(letter)).unwrap_or(input.len());
    if end == 0 {
        return None;
    }
    input.split_at_checked(end)
}
