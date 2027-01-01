use std::ops::Range;

#[cfg(creusot)]
use crate::logic::{has_line, size};
#[cfg(creusot)]
use creusot_std::macros::ensures;
#[cfg(not(creusot))]
use derive_more::{Display, From, Into};

/// A line of a text, counted from 0.
#[cfg_attr(
    not(creusot),
    derive(Debug, Default, Eq, From, Hash, Into, Ord, PartialEq, PartialOrd)
)]
#[derive(Clone, Copy)]
pub struct Line(pub u32);

impl Line {
    /// The number a reader knows it by, counted from 1.
    #[must_use]
    pub fn number(self) -> u32 {
        self.0.saturating_add(1)
    }

    #[cfg_attr(creusot, ensures(self.0@ + lines@ <= u32::MAX@ ==> result.0@ == self.0@ + lines@))]
    #[cfg_attr(creusot, ensures(self.0@ + lines@ > u32::MAX@ ==> result.0 == u32::MAX))]
    #[must_use]
    pub fn plus(self, lines: u32) -> Self {
        Self(self.0.saturating_add(lines))
    }

    #[cfg_attr(creusot, ensures(result@ == self.0@))]
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Lines that follow each other.
#[cfg_attr(
    not(creusot),
    derive(Debug, Default, Display, Eq, Hash, PartialEq),
    display("{}..{}", start.0, end.0)
)]
#[derive(Clone, Copy)]
pub struct LineRange {
    pub start: Line,
    /// The line after the last.
    pub end: Line,
}

impl From<Range<u32>> for LineRange {
    #[cfg_attr(creusot, ensures(result.start.0 == range.start && result.end.0 == range.end))]
    fn from(range: Range<u32>) -> Self {
        Self {
            start: Line(range.start),
            end: Line(range.end),
        }
    }
}

impl LineRange {
    #[cfg_attr(creusot, ensures(result@ == size(self)))]
    #[must_use]
    pub fn len(self) -> u32 {
        self.end.0.saturating_sub(self.start.0)
    }

    #[cfg_attr(creusot, ensures(result == (size(self) == 0)))]
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// The line that is `offset` lines after the first, if it is in the range.
    #[cfg_attr(creusot, ensures(match result {
        Some(line) => line.0@ == self.start.0@ + offset@ && has_line(self, line.0@),
        None => offset@ >= size(self),
    }))]
    #[must_use]
    pub fn at(self, offset: u32) -> Option<Line> {
        if offset < self.len() {
            Some(self.start.plus(offset))
        } else {
            None
        }
    }

    /// The first `length` lines, and those after them.
    #[cfg_attr(creusot, ensures(result.0.start == self.start && result.1.end == self.end))]
    #[cfg_attr(creusot, ensures(result.0.end == result.1.start))]
    #[cfg_attr(creusot, ensures(
        size(result.0) == if length@ < size(self) { length@ } else { size(self) }))]
    #[cfg_attr(creusot, ensures(size(result.0) + size(result.1) == size(self)))]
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

    #[cfg_attr(creusot, ensures(result == has_line(self, line.0@)))]
    #[must_use]
    pub fn contains(self, line: Line) -> bool {
        self.start.0 <= line.0 && line.0 < self.end.0
    }

    #[cfg(not(creusot))]
    pub fn iter(self) -> impl Iterator<Item = Line> {
        (self.start.0..self.end.0).map(Line)
    }
}

#[cfg(test)]
mod tests;
