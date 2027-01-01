use std::ops::Range;
use unicode_width::UnicodeWidthChar;

/// After how many columns a line of a commit message is too long.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Margins {
    pub subject: Option<u32>,
    pub body: Option<u32>,
}

/// Where the subject ends: at the first blank line, or at the end of the message.
#[must_use]
pub fn subject_end(message: &str) -> usize {
    let mut position: usize = 0;
    for line in message.split_inclusive('\n') {
        if line.trim().is_empty() {
            return position;
        }
        position = position.saturating_add(line.len());
    }
    message.len()
}

impl Margins {
    /// The parts of the lines that are past the margin, in bytes.
    #[must_use]
    pub fn overflow(self, message: &str) -> Vec<Range<usize>> {
        let subject_end = subject_end(message);
        let mut ranges = Vec::new();
        let mut position: usize = 0;
        for line in message.split_inclusive('\n') {
            let limit = if position < subject_end {
                self.subject
            } else {
                self.body
            };
            let text = line.trim_end_matches(['\r', '\n']);
            let end = position.saturating_add(text.len());
            let fitting = limit.and_then(|limit| fitting(text, limit));
            ranges.extend(fitting.map(|length| position.saturating_add(length)..end));
            position = position.saturating_add(line.len());
        }
        ranges
    }
}

/// How many bytes of the line are within `columns`, if not all are.
fn fitting(line: &str, columns: u32) -> Option<usize> {
    let mut column: usize = 0;
    let past = line.char_indices().find(|(_, letter)| {
        column = column.saturating_add(letter.width().unwrap_or_default());
        column > columns as usize
    });
    past.map(|(position, _)| position)
}

#[cfg(test)]
mod tests;
