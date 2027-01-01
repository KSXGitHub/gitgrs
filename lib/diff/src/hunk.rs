use crate::{Block, Hunk, Line, LineRange, Text};
use bstr::ByteSlice;
use gitgrs_hunk::group;

/// How much of the line that heads a hunk is shown, like in git.
const LONGEST_HEADING: usize = 80;

/// Group `blocks` into hunks with up to `context` unchanged lines around each block.
#[must_use]
pub fn hunks(old: &Text, blocks: &[Block], context: u32) -> Vec<Hunk> {
    let mut hunks = group(blocks, old.line_count(), context);
    add_headings(&mut hunks, old);
    hunks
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
