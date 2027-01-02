use gix::objs::commit::message::BodyRef;
use std::ops::Range;

/// A person that a trailer such as `Co-authored-by: Ada <ada@example.com>` names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrailerPerson {
    /// Where the name is in the message, in bytes.
    pub range: Range<usize>,
    pub name: String,
    pub email: String,
}

/// The people that the trailers of a message name, in the order of the text. What is a trailer
/// is decided as by `git interpret-trailers`.
#[must_use]
pub fn trailer_people(message: &str) -> Vec<TrailerPerson> {
    let body = BodyRef::from_bytes(message.as_bytes());
    let mut start = body.without_trailer().len();
    let trailers = message.get(start..).unwrap_or_default();
    let mut people = Vec::new();
    for line in trailers.split_inclusive('\n') {
        if let Some((value, name, email)) = take_person(line) {
            let start = start.saturating_add(value);
            people.push(TrailerPerson {
                range: start..start.saturating_add(name.len()),
                name: name.to_owned(),
                email: email.to_owned(),
            });
        }
        start = start.saturating_add(line.len());
    }
    people
}

/// Read a line that is a key, a colon, a name and an address. Returns where the name begins, the
/// name and the address.
fn take_person(line: &str) -> Option<(usize, &str, &str)> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim_end_matches([' ', '\t']);
    let is_in_key = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
    if key.is_empty() || !key.bytes().all(is_in_key) {
        return None;
    }
    let (name, email) = value.trim_end().strip_suffix('>')?.rsplit_once('<')?;
    let is_address = email.contains('@') && !email.contains(char::is_whitespace);
    let whole = name.trim();
    if whole.is_empty() || !is_address {
        return None;
    }
    let blank = name.len().checked_sub(name.trim_start().len())?;
    let before = line.len().checked_sub(value.len())?;
    Some((before.checked_add(blank)?, whole, email))
}

#[cfg(test)]
mod tests;
