//! What a server did with the commands of a push.

use crate::{RemoteError, RemoteResult};
use gitgrs_git::RefName;
use gix::bstr::{BStr, BString, ByteSlice};
use std::collections::BTreeMap;

/// The answer to a push.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Report {
    /// The server did not take the objects, and no ref was updated.
    Unpack(String),
    /// What happened to each ref.
    Refs(BTreeMap<BString, Verdict>),
    /// The server does not say what it did, which only very old ones do not.
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Verdict {
    Accepted,
    Refused(String),
}

impl Report {
    /// Read the lines of a report, each of which may end in a line end.
    pub(super) fn parse<'a>(lines: impl IntoIterator<Item = &'a BStr>) -> RemoteResult<Self> {
        let mut lines = lines.into_iter().map(without_line_end);
        let first = lines.next().unwrap_or_default();
        let unpack = take_keyword(first, "unpack").ok_or_else(|| broken(first))?;
        let mut refs = BTreeMap::new();
        for line in lines {
            let (name, verdict) = parse_verdict(line).ok_or_else(|| broken(line))?;
            refs.insert(name.to_owned(), verdict);
        }
        if unpack == "ok" {
            return Ok(Self::Refs(refs));
        }
        Ok(Self::Unpack(unpack.to_str_lossy().into_owned()))
    }

    pub(super) fn verdict(&self, name: &RefName) -> Verdict {
        match self {
            Self::Unpack(reason) => Verdict::Refused(reason.clone()),
            Self::Refs(refs) => refs
                .get(name.as_bstr())
                .cloned()
                .unwrap_or_else(|| Verdict::Refused("it does not say why".to_owned())),
            Self::Unknown => Verdict::Accepted,
        }
    }
}

/// The lines that `bytes` is made of, each with its length in front. They end
/// with a line of the length zero.
pub(super) fn parse_packet_lines(bytes: &[u8]) -> RemoteResult<Vec<&BStr>> {
    let mut lines = Vec::new();
    let mut rest = bytes;
    loop {
        let (line, after) = take_packet_line(rest).ok_or_else(|| broken(rest.as_bstr()))?;
        rest = after;
        match line {
            Some(line) => lines.push(line),
            None if rest.is_empty() => return Ok(lines),
            None => return Err(broken(rest.as_bstr())),
        }
    }
}

/// A line and what follows it. The line is nothing if it is the last one.
fn take_packet_line(bytes: &[u8]) -> Option<(Option<&BStr>, &[u8])> {
    const LENGTH_OF_LENGTH: usize = 4;
    let (length, rest) = bytes.split_at_checked(LENGTH_OF_LENGTH)?;
    if !length.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let length = usize::from_str_radix(length.to_str().ok()?, 16).ok()?;
    if length == 0 {
        return Some((None, rest));
    }
    let (line, rest) = rest.split_at_checked(length.checked_sub(LENGTH_OF_LENGTH)?)?;
    Some((Some(line.as_bstr()), rest))
}

fn without_line_end(line: &BStr) -> &BStr {
    line.strip_suffix(b"\n").unwrap_or(line).as_bstr()
}

fn parse_verdict(line: &BStr) -> Option<(&BStr, Verdict)> {
    if let Some(name) = take_keyword(line, "ok") {
        let is_name = !name.is_empty() && !name.contains(&b' ');
        return is_name.then_some((name, Verdict::Accepted));
    }
    let refused = take_keyword(line, "ng")?;
    let (name, reason) = refused.split_once_str(" ")?;
    let reason = reason.to_str_lossy().into_owned();
    (!name.is_empty()).then_some((name.as_bstr(), Verdict::Refused(reason)))
}

fn take_keyword<'a>(line: &'a BStr, keyword: &str) -> Option<&'a BStr> {
    line.strip_prefix(keyword.as_bytes())?
        .strip_prefix(b" ")
        .map(ByteSlice::as_bstr)
}

fn broken(line: &BStr) -> RemoteError {
    RemoteError::Protocol {
        reason: format!("“{line}” does not belong into the answer to a push"),
    }
}

#[cfg(test)]
mod tests;
