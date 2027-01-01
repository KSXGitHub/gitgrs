use derive_more::{Display, From, Into};
use std::ops::Range;

/// A line of a text, counted from 0.
#[derive(Clone, Copy, Debug, Default, Eq, From, Hash, Into, Ord, PartialEq, PartialOrd)]
pub struct Line(pub u32);

impl Line {
    /// The number a reader knows it by, counted from 1.
    #[must_use]
    pub fn number(self) -> u32 {
        self.0.saturating_add(1)
    }

    #[must_use]
    pub fn plus(self, lines: u32) -> Self {
        Self(self.0.saturating_add(lines))
    }

    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Lines that follow each other.
#[derive(Clone, Copy, Debug, Default, Display, Eq, Hash, PartialEq)]
#[display("{}..{}", start.0, end.0)]
pub struct LineRange {
    pub start: Line,
    /// The line after the last.
    pub end: Line,
}

impl From<Range<u32>> for LineRange {
    fn from(range: Range<u32>) -> Self {
        Self {
            start: Line(range.start),
            end: Line(range.end),
        }
    }
}

impl LineRange {
    #[must_use]
    pub fn len(self) -> u32 {
        self.end.0.saturating_sub(self.start.0)
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// The line that is `offset` lines after the first, if it is in the range.
    #[must_use]
    pub fn at(self, offset: u32) -> Option<Line> {
        (offset < self.len()).then(|| self.start.plus(offset))
    }

    /// The first `length` lines, and those after them.
    #[must_use]
    pub(crate) fn cut(self, length: u32) -> (Self, Self) {
        let middle = self.start.plus(length.min(self.len()));
        let head = Self {
            end: middle,
            ..self
        };
        let tail = Self {
            start: middle,
            ..self
        };
        (head, tail)
    }

    #[must_use]
    pub fn contains(self, line: Line) -> bool {
        self.start <= line && line < self.end
    }

    pub fn iter(self) -> impl Iterator<Item = Line> {
        (self.start.0..self.end.0).map(Line)
    }
}

#[cfg(test)]
mod tests;
