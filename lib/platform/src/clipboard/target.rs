use std::sync::Arc;

#[cfg(test)]
mod tests;

/// The forms in which programs pass a text on, the one that keeps the most of it first.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum TextTarget {
    Utf8String,
    PlainTextUtf8,
    PlainText,
    /// Latin-1, which has no more than 256 characters.
    Latin1,
}

impl TextTarget {
    /// The targets that keep the most of a text come first.
    pub(crate) const BEST_FIRST: [Self; 4] = [
        Self::Utf8String,
        Self::PlainTextUtf8,
        Self::PlainText,
        Self::Latin1,
    ];

    /// What to ask a program that does not say what it offers.
    pub(crate) const WIDELY_KNOWN: [Self; 2] = [Self::Utf8String, Self::Latin1];

    /// The name by which X11 and Wayland know it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Utf8String => "UTF8_STRING",
            Self::PlainTextUtf8 => "text/plain;charset=utf-8",
            Self::PlainText => "text/plain",
            Self::Latin1 => "STRING",
        }
    }

    /// Find a target by its name, in whichever case a program writes that.
    pub(crate) fn named(name: &str) -> Option<Self> {
        let mut targets = Self::BEST_FIRST.into_iter();
        targets.find(|target| target.name().eq_ignore_ascii_case(name))
    }

    /// UTF-8 takes no memory of its own.
    pub(crate) fn encode(self, text: &Arc<str>) -> Arc<[u8]> {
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
    pub(crate) fn decode(self, bytes: &[u8]) -> String {
        let text = match self {
            Self::Latin1 => bytes.iter().copied().map(char::from).collect(),
            _ => String::from_utf8_lossy(bytes).into_owned(),
        };
        text.trim_end_matches('\0').to_owned()
    }
}
