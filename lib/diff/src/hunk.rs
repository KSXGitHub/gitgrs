use crate::{Block, HeadingRule, Hunk, Line, LineRange, Text};
use bstr::ByteSlice;
use gitgrs_hunk::group;

/// How much of the line that heads a hunk is shown, like in git.
const LONGEST_HEADING: usize = 80;

/// Group `blocks` into hunks with up to `context` unchanged lines around each block, and give
/// them headings.
#[must_use]
pub fn hunks(old: &Text, blocks: &[Block], context: u32, rule: &HeadingRule) -> Vec<Hunk> {
    let mut hunks = group(blocks, old.line_count(), context);
    add_headings(&mut hunks, old, rule);
    hunks
}

/// Look for each heading back to the hunk before, whose own heading serves otherwise, so
/// that no line is looked at twice.
fn add_headings(hunks: &mut [Hunk], old: &Text, rule: &HeadingRule) {
    let mut searched = Line(0);
    let mut heading = Vec::new();
    for hunk in hunks {
        let above = LineRange {
            start: searched,
            end: hunk.old.start,
        };
        let found = (above.start.0..above.end.0)
            .rev()
            .find_map(|line| rule.heading(old.line(Line(line)).0));
        if let Some(line) = found {
            heading = shorten(line);
        }
        hunk.heading.clone_from(&heading);
        searched = hunk.old.start;
    }
}

fn shorten(line: &[u8]) -> Vec<u8> {
    let Some(start) = line.get(..LONGEST_HEADING).filter(|start| *start != line) else {
        return line.trim_ascii_end().to_owned();
    };
    // Git may end within a character of UTF-8.
    let whole = match start.to_str() {
        Err(error) if error.error_len().is_none() => start.get(..error.valid_up_to()),
        _ => None,
    };
    whole.unwrap_or(start).trim_ascii_end().to_owned()
}

#[cfg(test)]
mod tests;
