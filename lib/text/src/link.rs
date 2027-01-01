use crate::take::take_while;
use derive_more::{Display, Error};
use regex::Regex;
use std::ops::Range;

/// Schemes that are safe to open from text that anyone may have written.
const SCHEMES: &[&str] = &["https://", "http://", "ftp://", "mailto:"];

/// A part of a text that leads somewhere.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Link {
    /// Where it is, in bytes.
    pub range: Range<usize>,
    pub target: String,
    /// The index of the [`CustomLink`] that made it.
    pub custom: Option<usize>,
}

/// A pattern whose matches lead to an address, such as `#123` to an issue.
#[derive(Clone, Debug)]
pub struct CustomLink {
    pattern: Regex,
    replacement: String,
}

#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
pub struct InvalidPattern(#[error(not(source))] String);

impl PartialEq for CustomLink {
    fn eq(&self, other: &Self) -> bool {
        let key = |link: &Self| (link.pattern.as_str().to_owned(), link.replacement.clone());
        key(self) == key(other)
    }
}

impl CustomLink {
    /// `replacement` refers to the groups of the pattern as `\1`, and to the whole match as
    /// `\0`.
    ///
    /// # Errors
    ///
    /// If `pattern` is not a regular expression.
    pub fn new(pattern: &str, replacement: String) -> Result<Self, InvalidPattern> {
        let pattern = Regex::new(pattern)
            .map_err(|error| error.to_string())
            .map_err(InvalidPattern)?;
        Ok(Self {
            pattern,
            replacement,
        })
    }

    fn find(&self, text: &str) -> impl Iterator<Item = (Range<usize>, String)> {
        self.pattern.captures_iter(text).filter_map(|groups| {
            let range = groups.get(0)?.range();
            (!range.is_empty()).then(|| (range, self.expand(&groups)))
        })
    }

    fn expand(&self, groups: &regex::Captures<'_>) -> String {
        let mut target = String::new();
        let mut rest = self.replacement.as_str();
        while let Some((before, after)) = rest.split_once('\\') {
            target.push_str(before);
            let Some(digit) = after.chars().next() else {
                target.push('\\');
                rest = after;
                continue;
            };
            match digit.to_digit(10) {
                Some(group) => {
                    let group = groups.get(group as usize);
                    target.push_str(group.map(|group| group.as_str()).unwrap_or_default());
                }
                None => target.push(digit),
            }
            rest = after.strip_prefix(digit).unwrap_or_default();
        }
        target.push_str(rest);
        target
    }
}

/// The links in a text, in order. They do not overlap: an address comes before a custom
/// link, and a custom link before those after it.
#[must_use]
pub fn find_links(text: &str, custom: &[CustomLink]) -> Vec<Link> {
    let mut links: Vec<_> = Addresses { text, position: 0 }.collect();
    for (index, pattern) in custom.iter().enumerate() {
        // The matches of one pattern do not overlap each other.
        let is_free = |range: &Range<usize>| {
            let next = links.partition_point(|link| link.range.end <= range.start);
            let next = links.get(next);
            next.is_none_or(|next| range.end <= next.range.start)
        };
        let matches = pattern.find(text).filter(|(range, _)| is_free(range));
        let matches = matches.map(|(range, target)| Link {
            range,
            target,
            custom: Some(index),
        });
        let matches: Vec<_> = matches.collect();
        links.extend(matches);
        links.sort_by_key(|link| link.range.start);
    }
    links
}

/// The addresses in a text, one word after another.
struct Addresses<'text> {
    text: &'text str,
    position: usize,
}

impl Iterator for Addresses<'_> {
    type Item = Link;

    fn next(&mut self) -> Option<Link> {
        loop {
            let rest = self.text.get(self.position..)?;
            let skipped = rest.find(is_part)?;
            let start = self.position.saturating_add(skipped);
            let (word, _) = take_while(rest.get(skipped..)?, is_part)?;
            self.position = start.saturating_add(word.len());
            if let Some((length, target)) = take_address(word) {
                self.position = start.saturating_add(length);
                return Some(Link {
                    range: start..self.position,
                    target,
                    custom: None,
                });
            }
            // A word can hold an address without starting with it.
            self.position = next_start(self.text, start).unwrap_or(self.position);
        }
    }
}

/// Where in the word that starts at `start` another address could begin.
fn next_start(text: &str, start: usize) -> Option<usize> {
    let (word, _) = take_while(text.get(start..)?, is_part)?;
    let after_first = word.chars().next()?.len_utf8();
    let rest = word.get(after_first..)?;
    let next = SCHEMES
        .iter()
        .filter_map(|scheme| rest.find(scheme))
        .min()?;
    start.checked_add(after_first)?.checked_add(next)
}

/// Whether a character can be in an address. Brackets and quotes surround one.
fn is_part(letter: char) -> bool {
    !letter.is_whitespace() && !matches!(letter, '<' | '>' | '"' | '`' | '“' | '”')
}

/// How much of the word is an address, and what it leads to.
fn take_address(word: &str) -> Option<(usize, String)> {
    let has_scheme = |scheme: &&&str| {
        word.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    let address = trim_end(word);
    if let Some(scheme) = SCHEMES.iter().find(has_scheme) {
        return (address.len() > scheme.len()).then(|| (address.len(), address.to_owned()));
    }
    is_email(address).then(|| (address.len(), format!("mailto:{address}")))
}

/// Leave out the punctuation of the sentence around an address, and a bracket that it does
/// not open itself.
fn trim_end(mut word: &str) -> &str {
    loop {
        let trimmed = word.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_']);
        let is_closed = |open, close| trimmed.ends_with(close) && !trimmed.contains(open);
        let trimmed = if is_closed('(', ')') || is_closed('[', ']') || is_closed('{', '}') {
            trimmed.trim_end_matches([')', ']', '}'])
        } else {
            trimmed
        };
        if trimmed.len() == word.len() {
            return word;
        }
        word = trimmed;
    }
}

fn is_email(word: &str) -> bool {
    let Some((name, host)) = word.split_once('@') else {
        return false;
    };
    let is_name = |letter: char| letter.is_alphanumeric() || "._%+-".contains(letter);
    let is_label = |label: &str| {
        !label.is_empty()
            && label
                .chars()
                .all(|letter| letter.is_alphanumeric() || letter == '-')
    };
    !name.is_empty()
        && name.chars().all(is_name)
        && host.contains('.')
        && host.split('.').all(is_label)
}

#[cfg(test)]
mod tests;
