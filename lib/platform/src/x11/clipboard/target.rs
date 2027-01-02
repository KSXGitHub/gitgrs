use crate::x11::display::Atoms;
use std::sync::Arc;
use x11rb::protocol::xproto::{Atom, AtomEnum};

#[cfg(test)]
mod tests;

/// The forms in which programs pass a text on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TextTarget {
    Utf8String,
    PlainTextUtf8,
    PlainText,
    /// Latin-1, which has no more than 256 characters.
    Latin1,
}

impl TextTarget {
    /// The targets that keep the most of a text come first.
    pub(super) const BEST_FIRST: [Self; 4] = [
        Self::Utf8String,
        Self::PlainTextUtf8,
        Self::PlainText,
        Self::Latin1,
    ];

    /// What to ask a program that does not say what it offers.
    pub(super) const WIDELY_KNOWN: [Self; 2] = [Self::Utf8String, Self::Latin1];

    pub(super) fn atom(self, atoms: &Atoms) -> Atom {
        match self {
            Self::Utf8String => atoms.UTF8_STRING,
            Self::PlainTextUtf8 => atoms.PLAIN_TEXT_UTF8,
            Self::PlainText => atoms.PLAIN_TEXT,
            Self::Latin1 => AtomEnum::STRING.into(),
        }
    }

    /// UTF-8 takes no memory of its own.
    pub(super) fn encode(self, text: &Arc<str>) -> Arc<[u8]> {
        match self {
            Self::Latin1 => text
                .chars()
                .map(u8::try_from)
                .map(|byte| byte.unwrap_or(b'?'))
                .collect(),
            _ => Arc::clone(text).into(),
        }
    }

    /// Some programs count the zero that ends a C string as part of the text.
    pub(super) fn decode(self, bytes: &[u8]) -> String {
        let text = match self {
            Self::Latin1 => bytes.iter().copied().map(char::from).collect(),
            _ => String::from_utf8_lossy(bytes).into_owned(),
        };
        text.trim_end_matches('\0').to_owned()
    }
}
