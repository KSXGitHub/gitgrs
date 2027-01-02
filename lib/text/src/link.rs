use crate::{
    mail::{is_host, is_mail_uri, mail_uri, recipient, takes_mail},
    take::take_while,
};
use derive_more::{Display, Error};
use regex::Regex;
use std::ops::Range;

/// Schemes that are safe to open from text that anyone may have written.
const SCHEMES: &[&str] = &["https://", "http://", "ftp://", "mailto:"];

/// The brackets that can be in an address.
const BRACKETS: [(char, char); 4] = [('(', ')'), ('[', ']'), ('{', '}'), ('（', '）')];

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
            let target = lead(self.expand(&groups)).filter(|_| !range.is_empty())?;
            Some((range, target))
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
    let schemes = SCHEMES.iter().filter_map(|scheme| rest.find(scheme));
    let scheme = schemes.min().map(|next| next.saturating_add(after_first));
    let next = scheme.into_iter().chain(next_email(word)).min()?;
    start.checked_add(next)
}

/// Where an e-mail address could begin that the word does not start with.
fn next_email(word: &str) -> Option<usize> {
    let mut signs = word.match_indices('@');
    signs.find_map(|(sign, _)| {
        let before = word.get(..sign)?;
        let start = before.trim_end_matches(is_in_name).len();
        // Behind a slash, it is a part of an address of another kind.
        let is_apart = start > 0 && start < sign && !before.get(..start)?.ends_with('/');
        is_apart.then_some(start)
    })
}

/// Whether a character can be in an address. Some brackets and quotes only surround one.
fn is_part(letter: char) -> bool {
    !letter.is_whitespace()
        && !matches!(
            letter,
            '<' | '>' | '"' | '`' | '“' | '”' | '„' | '«' | '»' | '‹' | '›',
        )
        && !matches!(letter, '、' | '。' | '〈'..='】' | '〔'..='〛')
}

/// How much of the word is an address, and what it leads to.
fn take_address(word: &str) -> Option<(usize, String)> {
    let has_scheme = |scheme: &&&str| {
        word.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    if let Some(scheme) = SCHEMES.iter().find(has_scheme) {
        let address = trim_end(before_bracket(word));
        let target = lead(address.to_owned()).filter(|_| address.len() > scheme.len())?;
        return Some((address.len(), target));
    }
    let address = take_email(word).filter(|address| takes_mail(address))?;
    Some((address.len(), mail_uri(address)))
}

/// Leave nothing but the recipient in a link to an e-mail address. There is no link if nobody
/// reads the mail.
fn lead(target: String) -> Option<String> {
    if !is_mail_uri(&target) {
        return Some(target);
    }
    recipient(&target).map(|address| mail_uri(&address))
}

/// What comes before the first bracket that closes none of the word.
fn before_bracket(word: &str) -> &str {
    let ends = BRACKETS.iter().filter_map(|pair| unopened(word, *pair));
    let end = ends.min().unwrap_or(word.len());
    word.get(..end).unwrap_or(word)
}

/// Where the first closing bracket is that has no opening one.
fn unopened(word: &str, (opening, closing): (char, char)) -> Option<usize> {
    let mut open = 0_usize;
    let mut letters = word.char_indices();
    letters.find_map(|(at, letter)| {
        if letter == opening {
            open = open.saturating_add(1);
        } else if letter == closing {
            match open.checked_sub(1) {
                Some(left) => open = left,
                None => return Some(at),
            }
        }
        None
    })
}

/// Leave out the punctuation of the sentence around an address.
fn trim_end(word: &str) -> &str {
    word.trim_end_matches([
        '.', ',', ';', ':', '!', '?', '\'', '*', '_', '’', '…', '．', '，', '；', '：', '！', '？',
    ])
}

fn is_in_name(letter: char) -> bool {
    letter.is_alphanumeric() || "._%+-".contains(letter)
}

/// The e-mail address that the word starts with, whether or not it takes mail.
fn take_email(word: &str) -> Option<&str> {
    let (name, _) = take_while(word, is_in_name)?;
    let rest = word.strip_prefix(name)?.strip_prefix('@')?;
    let (host, _) = take_while(rest, |letter| {
        letter.is_alphanumeric() || matches!(letter, '-' | '.')
    })?;
    let host = trim_end(host);
    let rest = rest.strip_prefix(host)?;
    // `git@host:path` leads to a repository.
    let is_end = !rest.starts_with(['@', '/']) && (!rest.starts_with(':') || rest == ":");
    let length = word.len().checked_sub(rest.len())?;
    (is_end && is_host(host)).then(|| word.get(..length))?
}

#[cfg(test)]
mod tests;
