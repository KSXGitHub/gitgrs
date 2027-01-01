use crate::{Block, Line, LineRange, Text};
use bstr::ByteSlice;
use std::{fmt, ops::Range};

/// How much of the line that heads a hunk is shown, like in git.
const LONGEST_HEADING: usize = 80;

/// Blocks that are close to each other, with the unchanged lines around them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hunk {
    pub old: LineRange,
    pub new: LineRange,
    /// Which of the blocks are in it.
    pub blocks: Range<usize>,
    /// The line above it that says which function or section it is in.
    pub heading: String,
}

impl fmt::Display for Hunk {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (old, new) = (Extent(self.old), Extent(self.new));
        write!(formatter, "@@ -{old} +{new} @@")?;
        if !self.heading.is_empty() {
            write!(formatter, " {}", self.heading)?;
        }
        Ok(())
    }
}

/// A range in the notation of a hunk header.
struct Extent(LineRange);

impl fmt::Display for Extent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(range) = self;
        match range.len() {
            // Nothing is at the line after this one.
            0 => write!(formatter, "{},0", range.start.0),
            1 => write!(formatter, "{}", range.start.number()),
            count => write!(formatter, "{},{count}", range.start.number()),
        }
    }
}

/// Group `blocks` into hunks with up to `context` unchanged lines around each block.
#[must_use]
pub fn hunks(old: &Text, blocks: &[Block], context: u32) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let hunk = Hunk::around(index, *block, context, old.line_count());
        match hunks.last_mut() {
            Some(last) if hunk.old.start <= last.old.end => last.extend_to(&hunk),
            _ => hunks.push(hunk),
        }
    }
    add_headings(&mut hunks, old);
    hunks
}

impl Hunk {
    /// The hunk of one block, in a file whose old version has `line_count` lines.
    fn around(index: usize, block: Block, context: u32, line_count: u32) -> Self {
        let head = block.old.start.0.min(block.new.start.0).min(context);
        let tail = line_count.saturating_sub(block.old.end.0).min(context);
        let widen = |range: LineRange| LineRange {
            start: Line(range.start.0.saturating_sub(head)),
            end: range.end.plus(tail),
        };
        Self {
            old: widen(block.old),
            new: widen(block.new),
            blocks: index..index.saturating_add(1),
            heading: String::new(),
        }
    }

    fn extend_to(&mut self, next: &Self) {
        self.old.end = next.old.end;
        self.new.end = next.new.end;
        self.blocks.end = next.blocks.end;
    }
}

/// Look for each heading back to the hunk before, whose own heading serves otherwise, so
/// that no line is looked at twice.
fn add_headings(hunks: &mut [Hunk], old: &Text) {
    let mut searched = Line(0);
    let mut heading = String::new();
    for hunk in hunks {
        let above = LineRange {
            start: searched,
            end: hunk.old.start,
        };
        let found = (above.start.0..above.end.0)
            .rev()
            .map(|line| old.line(Line(line)).0)
            .find(|line| is_heading(line));
        if let Some(line) = found {
            heading = shorten(line);
        }
        hunk.heading.clone_from(&heading);
        searched = hunk.old.start;
    }
}

/// Git's rule for a file of a type it does not know.
fn is_heading(line: &[u8]) -> bool {
    line.first()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'))
}

fn shorten(line: &[u8]) -> String {
    let line = line.get(..LONGEST_HEADING).unwrap_or(line);
    line.to_str_lossy()
        .trim_end_matches(char::REPLACEMENT_CHARACTER)
        .trim_end()
        .to_owned()
}

#[cfg(test)]
mod tests;
