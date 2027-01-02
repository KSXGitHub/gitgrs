/// The longest run of characters that `is_part` accepts, which has to have one.
pub(crate) fn take_while(input: &str, is_part: impl Fn(char) -> bool) -> Option<(&str, &str)> {
    let end = input.find(|letter| !is_part(letter)).unwrap_or(input.len());
    input
        .split_at_checked(end)
        .filter(|(taken, _)| !taken.is_empty())
}
