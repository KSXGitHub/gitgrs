//! What GitLab says about its users: a list of objects in JSON whose values are plain.

use crate::take::{take_char, take_while};

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct User {
    pub(crate) id: u64,
    pub(crate) avatar_url: Option<String>,
}

enum Value<'text> {
    Text(String),
    /// A number, `true`, `false` or `null`.
    Word(&'text str),
}

/// Nothing if the text has another form.
pub(crate) fn parse(text: &str) -> Option<Vec<User>> {
    let mut rest = take_symbol(text, '[')?;
    let mut users = Vec::new();
    while let Some((user, after)) = take_user(rest) {
        users.push(user);
        rest = take_symbol(after, ',').unwrap_or(after);
    }
    let rest = take_symbol(rest, ']')?;
    rest.trim_start().is_empty().then_some(users)
}

fn take_user(input: &str) -> Option<(User, &str)> {
    let mut rest = take_symbol(input, '{')?;
    let (mut id, mut avatar_url) = (None, None);
    while let Some((name, value, after)) = take_field(rest) {
        match (name.as_str(), value) {
            ("id", Value::Word(word)) => id = word.parse().ok(),
            ("avatar_url", Value::Text(url)) => avatar_url = Some(url),
            _ => {}
        }
        rest = take_symbol(after, ',').unwrap_or(after);
    }
    let user = User {
        id: id?,
        avatar_url,
    };
    Some((user, take_symbol(rest, '}')?))
}

fn take_field(input: &str) -> Option<(String, Value<'_>, &str)> {
    let (name, rest) = take_text(input)?;
    let (value, rest) = take_value(take_symbol(rest, ':')?)?;
    Some((name, value, rest))
}

fn take_value(input: &str) -> Option<(Value<'_>, &str)> {
    if let Some((text, rest)) = take_text(input) {
        return Some((Value::Text(text), rest));
    }
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || "+-.".contains(letter);
    let (word, rest) = take_while(input.trim_start(), is_part)?;
    Some((Value::Word(word), rest))
}

fn take_text(input: &str) -> Option<(String, &str)> {
    let mut rest = take_symbol(input, '"')?;
    let mut text = String::new();
    loop {
        let (letter, after) = take_char(rest)?;
        rest = after;
        match letter {
            '"' => return Some((text, rest)),
            '\\' => {
                let (letter, after) = take_escape(rest)?;
                text.push(letter);
                rest = after;
            }
            _ => text.push(letter),
        }
    }
}

/// What follows a backslash. Half of a surrogate pair becomes a replacement character, as
/// no URL has one.
fn take_escape(input: &str) -> Option<(char, &str)> {
    let (letter, rest) = take_char(input)?;
    let letter = match letter {
        '"' | '\\' | '/' => letter,
        'b' => '\u{8}',
        'f' => '\u{c}',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'u' => return take_code(rest),
        _ => return None,
    };
    Some((letter, rest))
}

fn take_code(input: &str) -> Option<(char, &str)> {
    let (digits, rest) = input.split_at_checked(4)?;
    let code = u32::from_str_radix(digits, 16).ok()?;
    let letter = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
    Some((letter, rest))
}

fn take_symbol(input: &str, symbol: char) -> Option<&str> {
    input.trim_start().strip_prefix(symbol)
}

#[cfg(test)]
mod tests;
