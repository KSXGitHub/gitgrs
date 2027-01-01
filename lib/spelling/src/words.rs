use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// How far to look around the visible part of a line for where it begins and ends.
const LONGEST_REACH: usize = 4096;
/// The shortest form of a commit id that git gives by itself.
const SHORTEST_ID: usize = 7;
const FENCE: &str = "```";

/// The words of a commit message whose spelling can be checked, in bytes. Only those in the
/// lines that `visible` touches are looked for.
///
/// Left out is what is not meant to be in a dictionary: addresses, paths, commit ids, names
/// in code, and what is in backticks, comments or trailers.
#[must_use]
pub fn words(message: &str, visible: Range<usize>) -> Vec<Range<usize>> {
    let visible = whole_lines(message, visible);
    let trailers = trailers_start(message);
    let before = message.get(..visible.start).unwrap_or_default();
    let mut is_code = before.lines().filter(|line| is_fence(line)).count() % 2 == 1;
    let mut found = Vec::new();
    let mut start = visible.start;
    for line in message
        .get(visible)
        .unwrap_or_default()
        .split_inclusive('\n')
    {
        if is_fence(line) {
            is_code = !is_code;
        } else if !is_code && !line.starts_with('#') && start < trailers {
            let words = words_of_line(line).into_iter();
            found.extend(words.map(|word| shift(word, start)));
        }
        start = start.saturating_add(line.len());
    }
    found
}

fn is_fence(line: &str) -> bool {
    line.trim_start().starts_with(FENCE)
}

fn shift(range: Range<usize>, by: usize) -> Range<usize> {
    range.start.saturating_add(by)..range.end.saturating_add(by)
}

/// Extend a range to the lines that it touches. In a line that is very long, it ends at a
/// space instead.
fn whole_lines(message: &str, range: Range<usize>) -> Range<usize> {
    let start = message.floor_char_boundary(range.start);
    let end = message.ceil_char_boundary(range.end.max(start));
    let furthest = message.floor_char_boundary(start.saturating_sub(LONGEST_REACH));
    let reach = message.get(furthest..start).unwrap_or_default();
    let line = reach.rfind('\n').map(|found| found.saturating_add(1));
    let start = match line {
        Some(line) => furthest.saturating_add(line),
        None if furthest == 0 => 0,
        None => reach
            .find(' ')
            .map(|space| furthest.saturating_add(space))
            .unwrap_or(start),
    };
    let furthest = message.ceil_char_boundary(end.saturating_add(LONGEST_REACH));
    let reach = message.get(end..furthest).unwrap_or_default();
    let stop = reach.find('\n').or_else(|| {
        if furthest >= message.len() {
            Some(reach.len())
        } else {
            reach.rfind(' ')
        }
    });
    start..stop.map(|stop| end.saturating_add(stop)).unwrap_or(end)
}

/// Where the trailers start, such as `Signed-off-by`. They are the last paragraph, unless
/// that is the subject.
fn trailers_start(message: &str) -> usize {
    let text = message.trim_end();
    let Some((before, last)) = text.rsplit_once("\n\n") else {
        return message.len();
    };
    let is_continued = |line: &str| line.starts_with([' ', '\t']);
    let mut lines = last.lines();
    let is_block = lines.next().is_some_and(is_trailer)
        && lines.all(|line| is_trailer(line) || is_continued(line));
    if is_block {
        before.len()
    } else {
        message.len()
    }
}

fn is_trailer(line: &str) -> bool {
    line.starts_with("(cherry picked from commit ")
        || line.split_once(": ").is_some_and(|(name, _)| {
            let is_part = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
            !name.is_empty() && name.chars().all(is_part)
        })
}

fn words_of_line(line: &str) -> Vec<Range<usize>> {
    let mut left_out = quoted(line);
    left_out.extend(
        tokens(line)
            .filter(|(_, token)| is_code(token))
            .map(|(range, _)| range),
    );
    let is_left_out = |word: &Range<usize>| {
        left_out
            .iter()
            .any(|range| range.start < word.end && word.start < range.end)
    };
    let words = line.unicode_word_indices();
    let words = words.filter(|(_, word)| is_prose(word));
    words
        .map(|(start, word)| start..start.saturating_add(word.len()))
        .filter(|word| !is_left_out(word))
        .collect()
}

/// What is between two backticks.
fn quoted(line: &str) -> Vec<Range<usize>> {
    let mut marks = line.match_indices('`').map(|(mark, _)| mark);
    let mut ranges = Vec::new();
    while let (Some(open), Some(close)) = (marks.next(), marks.next()) {
        ranges.push(open..close);
    }
    ranges
}

/// The parts between white space.
fn tokens(line: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    let mut end: usize = 0;
    line.split_inclusive(char::is_whitespace).map(move |token| {
        let start = end;
        end = start.saturating_add(token.len());
        (start..end, token.trim_end())
    })
}

/// Whether a part between white space is an address, a path, an option, a name with a scope,
/// or anything else that no one would write in a sentence.
fn is_code(token: &str) -> bool {
    let token = token.trim_start_matches(['(', '[', '{', '"', '\'', '“', '‘', '*']);
    let is_option = token.strip_prefix('-').is_some_and(|rest| {
        rest.starts_with(|letter: char| letter.is_alphanumeric() || letter == '-')
    });
    let is_called = token.char_indices().any(|(position, letter)| {
        let before = token.get(..position).unwrap_or_default();
        matches!(letter, '(' | '[' | '{' | '<') && before.ends_with(char::is_alphanumeric)
    });
    is_option || is_called || token.contains("::") || token.contains(['/', '\\', '@', '=', '$'])
}

fn is_prose(word: &str) -> bool {
    let mut letters = word.chars();
    let is_unusual = |letter: char| {
        letter.is_numeric() || letter.is_uppercase() || matches!(letter, '_' | '.' | ':')
    };
    let first = letters.next();
    let is_id = word.len() >= SHORTEST_ID && word.bytes().all(|byte| byte.is_ascii_hexdigit());
    first.is_some_and(char::is_alphabetic)
        && !word.contains(is_unspaced)
        && !letters.any(is_unusual)
        && !is_id
}

/// Whether the letter is from a script that has no spaces between words, which the
/// segmentation cannot find then.
fn is_unspaced(letter: char) -> bool {
    matches!(
        u32::from(letter),
        0x0e00..=0x0eff // Thai and Lao
        | 0x1000..=0x109f // Burmese
        | 0x1780..=0x17ff // Khmer
        | 0x3040..=0x30ff // Hiragana and Katakana
        | 0x3400..=0x9fff // Chinese characters
        | 0xf900..=0xfaff
        | 0x20000..=0x3ffff,
    )
}

#[cfg(test)]
mod tests;
