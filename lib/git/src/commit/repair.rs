//! Commits that old tools wrote, and that git reads although it would not write them.

use bstr::{BString, ByteSlice};
use gix::actor::SignatureRef;
use std::borrow::Cow;

/// The lines of a commit before its message.
#[derive(Default)]
struct Header<'commit> {
    /// The tree and the parents.
    links: Vec<&'commit [u8]>,
    author: &'commit [u8],
    committer: &'commit [u8],
    others: Vec<&'commit [u8]>,
}

/// The commit with signatures that the library can read, or nothing if it can read the commit
/// as it is. What the signatures say is kept as far as it makes sense.
pub(crate) fn repaired(commit: &[u8]) -> Option<Vec<u8>> {
    let (header, message) = take_header(commit);
    if message.is_some() && is_legible(header.author) && is_legible(header.committer) {
        return None;
    }
    let author = [b"author ", repaired_signature(header.author).as_ref()].concat();
    let committer = [b"committer ", repaired_signature(header.committer).as_ref()].concat();
    let lines = header.links.into_iter().chain([&*author, &*committer]);
    let lines = lines.chain(header.others);
    Some(bstr::join(
        "\n",
        lines.chain([b"", message.unwrap_or_default()]),
    ))
}

/// The commit as if it were the first of its history.
pub(crate) fn without_parents(commit: &[u8]) -> Vec<u8> {
    let end = commit.find("\n\n").unwrap_or(commit.len());
    let (header, rest) = commit.split_at_checked(end).unwrap_or((commit, b""));
    let lines = header.lines_with_terminator();
    let lines = lines.filter(|line| !line.starts_with(b"parent "));
    lines.chain([rest]).collect::<Vec<_>>().concat()
}

/// The header of a commit, and the message if there is one.
fn take_header(commit: &[u8]) -> (Header<'_>, Option<&[u8]>) {
    let mut header = Header::default();
    let mut lines = commit.lines_with_terminator();
    while let Some(line) = lines.next() {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        if line.is_empty() {
            return (header, Some(lines.as_bytes()));
        }
        if line.starts_with(b"tree ") || line.starts_with(b"parent ") {
            header.links.push(line);
        } else if let Some(author) = line.strip_prefix(b"author ") {
            header.author = author;
        } else if let Some(committer) = line.strip_prefix(b"committer ") {
            header.committer = committer;
        } else {
            header.others.push(line);
        }
    }
    (header, None)
}

fn is_legible(signature: &[u8]) -> bool {
    let mut rest = signature;
    let read = SignatureRef::from_bytes_consuming(&mut rest);
    let time = read.map(|signature| signature.time());
    rest.is_empty() && matches!(time, Ok(Ok(_)))
}

fn repaired_signature(signature: &[u8]) -> Cow<'_, [u8]> {
    if is_legible(signature) {
        return signature.into();
    }
    let (person, when) = split_person(signature);
    let (name, email) = split_name(person);
    let mut words = when.fields();
    let seconds = words.next().filter(|word| is_number(word)).unwrap_or(b"0");
    let zone = words
        .next()
        .and_then(zone)
        .unwrap_or_else(|| "+0000".into());
    let parts: [&[u8]; 7] = [&name, b" <", &email, b"> ", seconds, b" ", &zone];
    parts.concat().into()
}

/// Who signed, and when.
fn split_person(signature: &[u8]) -> (&[u8], &[u8]) {
    if let Some((person, when)) = signature.rsplit_once_str(">") {
        return (person, when);
    }
    let mut end = signature.len();
    for word in signature.rsplit_str(" ") {
        let start = end.saturating_sub(word.len());
        if is_number(word) {
            return signature.split_at_checked(start).unwrap_or_default();
        }
        end = start.saturating_sub(1);
    }
    (signature, b"")
}

/// The name and the e-mail address, neither with a sign that would end it.
fn split_name(person: &[u8]) -> (BString, BString) {
    let (name, email) = person.split_once_str("<").unwrap_or_else(|| {
        let person = person.trim_ascii();
        match person.rsplit_once_str(" ") {
            Some((name, email)) if email.contains(&b'@') => (name, email),
            _ => (person, b""),
        }
    });
    let clean = |text: &[u8]| {
        let text = text.replace("<", "").replace(">", "");
        BString::from(text.trim_ascii())
    };
    (clean(name), clean(email))
}

fn is_number(word: &[u8]) -> bool {
    !word.is_empty() && word.iter().all(u8::is_ascii_digit)
}

/// An offset from UTC such as `+0700`, which some tools write with a colon.
fn zone(word: &[u8]) -> Option<BString> {
    let (sign, digits) = word.split_at_checked(1)?;
    let digits = digits.replace(":", "");
    let is_zone = matches!(sign, b"+" | b"-") && is_number(&digits) && digits.len() <= 4;
    is_zone.then(|| format!("{}{:0>4}", sign.as_bstr(), digits.as_bstr()).into())
}

#[cfg(test)]
mod tests;
