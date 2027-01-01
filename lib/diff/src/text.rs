use crate::{Line, LineRange};
use bstr::ByteSlice;
use derive_more::{Display, Error};
use std::{fmt, sync::Arc};

/// A file with more bytes than a [`u32`] can count.
#[derive(Clone, Copy, Debug, Display, Eq, Error, PartialEq)]
#[display("the file is too long to be shown as text")]
pub struct TooLong;

/// The bytes of a file and where its lines end. Cloning it is cheap.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct Text {
    bytes: Arc<[u8]>,
    ends: Arc<[u32]>,
}

impl fmt::Debug for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Text({:?})", self.bytes.as_bstr())
    }
}

impl TryFrom<Vec<u8>> for Text {
    type Error = TooLong;

    fn try_from(bytes: Vec<u8>) -> Result<Self, TooLong> {
        let length = u32::try_from(bytes.len()).map_err(|_| TooLong)?;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the length fits, and so does a place before it"
        )]
        let newlines = bytes.find_iter(b"\n").map(|at| at.saturating_add(1) as u32);
        let mut ends: Vec<_> = newlines.collect();
        if ends.last().copied().unwrap_or_default() != length {
            ends.push(length);
        }
        Ok(Self {
            bytes: bytes.into(),
            ends: ends.into(),
        })
    }
}

impl Text {
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// How many lines there are. One without a terminator counts.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "there are no more lines than bytes, which a `u32` can count"
    )]
    pub fn line_count(&self) -> u32 {
        self.ends.len() as u32
    }

    #[must_use]
    pub fn all_lines(&self) -> LineRange {
        (0..self.line_count()).into()
    }

    /// The bytes of a line with its terminator, or nothing past the end.
    #[must_use]
    pub fn raw_line(&self, line: Line) -> &[u8] {
        let index = line.index();
        let end = self.ends.get(index).copied().unwrap_or_default() as usize;
        let start = match index.checked_sub(1) {
            Some(previous) => self.ends.get(previous).copied().unwrap_or_default() as usize,
            None => 0,
        };
        self.bytes.get(start..end).unwrap_or_default()
    }

    /// The bytes of a line without its terminator, along with what the terminator was.
    #[must_use]
    pub fn line(&self, line: Line) -> (&[u8], Ending) {
        let raw = self.raw_line(line);
        if let Some(content) = raw.strip_suffix(b"\r\n") {
            (content, Ending::CrLf)
        } else if let Some(content) = raw.strip_suffix(b"\n") {
            (content, Ending::Lf)
        } else {
            (raw, Ending::Missing)
        }
    }

    /// Whether the last line has no terminator.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.bytes.last().is_some_and(|byte| *byte != b'\n')
    }

    /// How a line that is added to this text has to end.
    #[must_use]
    pub fn usual_ending(&self) -> &'static [u8] {
        match self.line(Line(0)) {
            (_, Ending::CrLf) => b"\r\n",
            (_, Ending::Lf | Ending::Missing) => b"\n",
        }
    }
}

/// What ends a line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ending {
    Lf,
    CrLf,
    /// The text ends first.
    Missing,
}

#[cfg(test)]
mod tests;
