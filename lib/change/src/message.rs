//! The text of a commit message, on its way from the user to git and back.

use crate::{ChangeError, ChangeResult};
use bstr::{BStr, BString, ByteSlice};
use gitgrs_git::Identity;
use gix::filter::plumbing::encoding::{Encoding, convert};

/// Clean a message as `git stripspace` does: no white space at the end of a line,
/// no blank lines around the text, and single ones within it. Lines that start with
/// `#` stay.
#[must_use]
pub fn tidy_message(text: &str) -> String {
    tidy(text.as_bytes()).to_string()
}

/// What [`tidy_message`] does, for a message in any encoding that a commit can have.
pub(crate) fn tidy(message: &[u8]) -> BString {
    let mut tidied = BString::default();
    let mut is_after_blank = false;
    for line in message.split_str(b"\n") {
        // Git refuses a commit with a NUL in it.
        let line = line.replace(b"\0", b"");
        let line = line.trim_end_with(|character| matches!(character, ' ' | '\t' | '\r'));
        if line.is_empty() {
            is_after_blank = true;
            continue;
        }
        if is_after_blank && !tidied.is_empty() {
            tidied.push(b'\n');
        }
        is_after_blank = false;
        tidied.extend_from_slice(line);
        tidied.push(b'\n');
    }
    tidied
}

/// Add the trailer that certifies a commit, unless it is among the trailers of the
/// message already.
pub(crate) fn sign_off(message: &str, committer: &Identity) -> String {
    let trailer = format!("Signed-off-by: {committer}");
    let trailers = message
        .trim_end()
        .rsplit_once("\n\n")
        .map(|(_, last_paragraph)| last_paragraph)
        .filter(|paragraph| is_trailer_block(paragraph));
    let separator = match trailers {
        Some(trailers) if has_line(trailers, &trailer) => return message.to_owned(),
        Some(_) => "",
        None => "\n",
    };
    format!("{message}{separator}{trailer}\n")
}

/// Whether a line of `text` is `wanted`, whatever the case.
fn has_line(text: &str, wanted: &str) -> bool {
    let wanted = wanted.to_lowercase();
    text.lines().any(|line| line.to_lowercase() == wanted)
}

/// The rule of `git interpret-trailers`: every line is a trailer, or one of git's own
/// is among them and a quarter of the lines are trailers.
fn is_trailer_block(paragraph: &str) -> bool {
    let (mut trailers, mut others) = (0_usize, 0_usize);
    let mut has_own = false;
    for line in paragraph.lines() {
        let is_continuation = line.starts_with([' ', '\t']) && trailers > 0;
        if is_continuation {
            continue;
        }
        let is_own =
            line.starts_with("Signed-off-by: ") || line.starts_with("(cherry picked from commit ");
        has_own |= is_own;
        if is_own || is_trailer(line) {
            trailers = trailers.saturating_add(1);
        } else {
            others = others.saturating_add(1);
        }
    }
    others == 0 || (has_own && trailers.saturating_mul(3) >= others)
}

fn is_trailer(line: &str) -> bool {
    line.split_once(':').is_some_and(|(token, _)| {
        let token = token.trim_end_matches([' ', '\t']);
        !token.is_empty()
            && token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

/// The first line.
pub(crate) fn subject(message: &str) -> &str {
    message.lines().next().unwrap_or_default()
}

const COMMIT_ENCODING: &str = "i18n.commitEncoding";

/// A message in the encoding that the configuration asks for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Encoded {
    pub(crate) bytes: BString,
    /// What the commit says about it, unless it is UTF-8.
    pub(crate) encoding: Option<BString>,
}

impl Encoded {
    /// What the logs of references quote.
    pub(crate) fn subject(&self) -> BString {
        let encoding = self.encoding.as_ref().map(|label| label.as_bstr());
        match encoding {
            Some(_) => subject(&decode(self.bytes.as_bstr(), encoding)).into(),
            None => self.bytes.lines().next().unwrap_or_default().into(),
        }
    }
}

/// Write a message in the encoding that the configuration asks for. One that is not UTF-8,
/// because it has the name of a branch, stays as it is.
pub(crate) fn encode(local: &gix::Repository, message: &[u8]) -> ChangeResult<Encoded> {
    let configured = local.config_snapshot().string(COMMIT_ENCODING);
    let unable = |label: &BStr| ChangeError::Encoding(label.to_string());
    let Some(label) = configured.filter(|label| !is_utf8(label.as_bstr())) else {
        return Ok(Encoded {
            bytes: message.into(),
            encoding: None,
        });
    };
    let encoding = Encoding::for_label(&label).ok_or_else(|| unable(label.as_bstr()))?;
    if message.to_str().is_err() {
        return Ok(Encoded {
            bytes: message.into(),
            encoding: Some(label),
        });
    }
    let bytes = convert(message, Encoding::Utf8, encoding)
        .ok()
        .filter(|bytes| !bytes.contains(&0))
        .ok_or_else(|| unable(label.as_bstr()))?;
    Ok(Encoded {
        bytes: bytes.into(),
        encoding: Some(label),
    })
}

/// Convert a name to the encoding of the message of a commit, because git reads the name and
/// the message in the same encoding. A name that the encoding cannot hold stays as it is.
pub(crate) fn encode_text(text: &BStr, encoding: Option<&BString>) -> BString {
    let encoding = encoding.and_then(|label| Encoding::for_label(label));
    let encoded = encoding.and_then(|encoding| convert(text, Encoding::Utf8, encoding).ok());
    match encoded {
        Some(bytes) => bytes.into(),
        None => text.to_owned(),
    }
}

/// The text of a message. Bytes that the encoding has no text for are taken for Latin-1.
pub(crate) fn decode(bytes: &BStr, encoding: Option<&BStr>) -> String {
    let converted = encoding
        .and_then(|label| Encoding::for_label(label))
        .and_then(|encoding| convert(bytes, encoding, Encoding::Utf8).ok());
    match converted {
        Some(text) => mend_utf8(&text),
        None => mend_utf8(bytes),
    }
}

/// Take each byte that is not UTF-8 for a character of Latin-1. Git does so with the message of a
/// commit that it writes.
pub(crate) fn mend_utf8(bytes: &[u8]) -> String {
    let mut text = String::new();
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(chunk.invalid().iter().copied().map(char::from));
    }
    text
}

/// What [`encode`] writes, read back.
pub(crate) fn decode_configured(local: &gix::Repository, bytes: &BStr) -> String {
    let configured = local.config_snapshot().string(COMMIT_ENCODING);
    decode(bytes, configured.as_ref().map(|label| label.as_bstr()))
}

fn is_utf8(label: &BStr) -> bool {
    label.is_empty() || Encoding::for_label(label) == Some(Encoding::Utf8)
}

#[cfg(test)]
mod tests;
