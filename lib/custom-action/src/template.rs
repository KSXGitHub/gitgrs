//! A command with placeholders in it.

use crate::{
    ActionError, Values,
    script::{Quoting, script_pieces, script_position},
    take::{take_char, take_while},
    values::Placeholder,
};
use bstr::{BStr, BString, ByteSlice};
use derive_more::{Display, Error};
use std::ffi::OsString;

/// A command that ends inside of a quotation.
#[derive(Clone, Copy, Debug, Display, Eq, Error, PartialEq)]
#[display("a quotation in the command does not end")]
pub struct UnbalancedQuotes;

/// A command, split into words whose placeholders are still to be filled.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Template {
    words: Vec<Word>,
}

type Word = Vec<Piece>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Piece {
    Text(String),
    Placeholder(Placeholder),
    /// A placeholder in a script. Its value in the text of the script could be a command, so
    /// that the shell looks it up in a variable instead.
    Variable(Placeholder, Quoting),
}

impl Template {
    /// Split a command as a shell would.
    ///
    /// # Errors
    ///
    /// If a quotation does not end.
    pub fn parse(command: &str) -> Result<Self, UnbalancedQuotes> {
        let words = split_words(command)?;
        let script = script_position(&words);
        let pieces = |(position, word): (usize, &String)| {
            if Some(position) == script {
                script_pieces(word)
            } else {
                pieces(word)
            }
        };
        Ok(Self {
            words: words.iter().enumerate().map(pieces).collect(),
        })
    }

    /// Whether the user has to enter something first.
    #[must_use]
    pub fn needs_input(&self) -> bool {
        self.has(Placeholder::Input)
    }

    /// Whether the user has to agree first.
    #[must_use]
    pub fn needs_consent(&self) -> bool {
        self.has(Placeholder::Question)
    }

    fn has(&self, wanted: Placeholder) -> bool {
        let mut pieces = self.words.iter().flatten();
        pieces.any(|piece| match piece {
            Piece::Placeholder(placeholder) | Piece::Variable(placeholder, _) => {
                *placeholder == wanted
            }
            Piece::Text(_) => false,
        })
    }

    /// Whether the program is git, which takes each of its words as it is.
    fn is_git(&self) -> bool {
        self.words.first().is_some_and(
            |word| matches!(word.as_slice(), [Piece::Text(program)] if program == "git"),
        )
    }

    /// The words with the values in them.
    pub(crate) fn fill(&self, values: &Values) -> Result<Vec<OsString>, ActionError> {
        let mut words = Vec::with_capacity(self.words.len());
        for word in &self.words {
            // A question leaves no trace, not even an empty word.
            if word.as_slice() == [Piece::Placeholder(Placeholder::Question)] {
                continue;
            }
            let is_for_git = self.is_git() && matches!(word.as_slice(), [Piece::Placeholder(_)]);
            words.push(fill(word, values, is_for_git)?);
        }
        Ok(words)
    }
}

/// Refuse a value of a repository that could be more than a value.
///
/// Which programs hand their words to a shell cannot be known, as `ssh`, `su -c` and `watch` do.
fn check(value: &BStr, is_for_git: bool) -> Result<(), ActionError> {
    let is_harmless = |byte: &u8| {
        !byte.is_ascii() || byte.is_ascii_alphanumeric() || b"/._-+@=,%#".contains(byte)
    };
    // Only at the start of a word does this sign begin a comment.
    let is_comment = value.starts_with(b"#");
    if !is_for_git && (is_comment || !value.iter().all(is_harmless)) {
        return Err(ActionError::TakenForCommand(value.to_string()));
    }
    Ok(())
}

fn fill(word: &[Piece], values: &Values, is_for_git: bool) -> Result<OsString, ActionError> {
    let mut filled = BString::default();
    for piece in word {
        let (placeholder, quoting) = match piece {
            Piece::Text(text) => {
                filled.extend_from_slice(text.as_bytes());
                continue;
            }
            Piece::Placeholder(placeholder) => (*placeholder, None),
            Piece::Variable(placeholder, quoting) => (*placeholder, Some(quoting)),
        };
        let value = values.get(placeholder);
        if placeholder.is_foreign() {
            // Where a word of a script starts is not known.
            let may_start = filled.is_empty() || quoting.is_some();
            if may_start && value.starts_with(b"-") {
                return Err(ActionError::TakenForOption(value.to_string()));
            }
            check(value, is_for_git)?;
        }
        match quoting {
            Some(_) if placeholder == Placeholder::Question => {}
            Some(quoting) => filled.extend_from_slice(quoting.variable(placeholder).as_bytes()),
            None => filled.extend_from_slice(value),
        }
    }
    Ok(filled.to_os_str_lossy().into_owned())
}

fn pieces(word: &str) -> Word {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut rest = word;
    while let Some((letter, after)) = take_char(rest) {
        if let Some((placeholder, after)) = take_placeholder(rest) {
            if !text.is_empty() {
                pieces.push(Piece::Text(std::mem::take(&mut text)));
            }
            pieces.push(Piece::Placeholder(placeholder));
            rest = after;
        } else {
            text.push(letter);
            rest = after;
        }
    }
    if !text.is_empty() || pieces.is_empty() {
        pieces.push(Piece::Text(text));
    }
    pieces
}

/// A placeholder that is spelled `$name` or `${name}`. Anything else with a dollar sign is
/// text.
pub(crate) fn take_placeholder(input: &str) -> Option<(Placeholder, &str)> {
    let after = input.strip_prefix('$')?;
    let is_name = |letter: char| letter.is_ascii_alphanumeric() || "_-".contains(letter);
    if let Some(braced) = after.strip_prefix('{') {
        let (name, rest) = take_while(braced, is_name)?;
        return Some((Placeholder::named(name)?, rest.strip_prefix('}')?));
    }
    let (longest, _) = take_while(after, is_name)?;
    // In `$sha-old`, only `sha` is a name.
    let ends = longest.char_indices().map(|(start, _)| start);
    let ends = ends.chain([longest.len()]).rev();
    let mut names = ends.filter_map(|end| after.split_at_checked(end));
    names.find_map(|(name, rest)| {
        let is_cut = rest.starts_with(|next: char| next == '_' || next.is_ascii_alphanumeric());
        let placeholder = Placeholder::named(name).filter(|_| !is_cut)?;
        Some((placeholder, rest))
    })
}

/// Split a command into words at the spaces outside of quotations.
fn split_words(command: &str) -> Result<Vec<String>, UnbalancedQuotes> {
    let mut words = Vec::new();
    let mut rest = command.trim_start();
    while !rest.is_empty() {
        let (word, after) = take_word(rest)?;
        words.push(word);
        rest = after.trim_start();
    }
    Ok(words)
}

fn take_word(input: &str) -> Result<(String, &str), UnbalancedQuotes> {
    let mut word = String::new();
    let mut rest = input;
    while let Some((letter, after)) = take_char(rest) {
        rest = match letter {
            _ if letter.is_whitespace() => break,
            '\'' => {
                let (quoted, after) = after.split_once('\'').ok_or(UnbalancedQuotes)?;
                word.push_str(quoted);
                after
            }
            '"' => take_double_quoted(after, &mut word)?,
            '\\' => {
                let (escaped, after) = take_char(after).ok_or(UnbalancedQuotes)?;
                word.push(escaped);
                after
            }
            _ => {
                word.push(letter);
                after
            }
        };
    }
    Ok((word, rest))
}

/// The rest of a quotation whose first sign is gone.
fn take_double_quoted<'text>(
    input: &'text str,
    word: &mut String,
) -> Result<&'text str, UnbalancedQuotes> {
    let mut rest = input;
    loop {
        let (letter, after) = take_char(rest).ok_or(UnbalancedQuotes)?;
        rest = after;
        match letter {
            '"' => return Ok(rest),
            '\\' => {
                let (escaped, after) = take_char(rest).ok_or(UnbalancedQuotes)?;
                // Before any other letter, a backslash is one.
                if !matches!(escaped, '"' | '\\' | '$' | '`') {
                    word.push('\\');
                }
                word.push(escaped);
                rest = after;
            }
            _ => word.push(letter),
        }
    }
}

#[cfg(test)]
mod tests;
