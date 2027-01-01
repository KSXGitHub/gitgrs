//! Commands that hand a script to a shell, as in `bash -c 'git log $sha | less'`.

use crate::{
    take::take_char,
    template::{Piece, take_placeholder},
    values::Placeholder,
};
use std::mem;

const SHELLS: [&str; 7] = ["ash", "bash", "dash", "fish", "ksh", "sh", "zsh"];

/// Which word is the script, if one of the words before it is a shell.
pub(crate) fn script_position(words: &[String]) -> Option<usize> {
    let mut words = words.iter().enumerate();
    words.find(|(_, word)| {
        let name = word.rsplit('/').next();
        name.is_some_and(|name| SHELLS.contains(&name))
    })?;
    let mut has_script = false;
    while let Some((position, word)) = words.next() {
        let is_option = word.starts_with(['-', '+']);
        match word.strip_prefix('-') {
            _ if !is_option => return has_script.then_some(position),
            Some(letters) if !letters.starts_with('-') => {
                has_script |= letters.contains('c');
                if letters.contains('o') {
                    // The name of an option follows, such as `pipefail`.
                    words.next();
                }
            }
            _ => {}
        }
    }
    None
}

/// The quotation that a place in a script is in.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Quoting {
    #[default]
    None,
    Single,
    Double,
}

impl Quoting {
    /// The quotation behind a letter.
    fn after(self, letter: char) -> Self {
        match (self, letter) {
            (Self::None, '\'') => Self::Single,
            (Self::None, '"') => Self::Double,
            (Self::Single, '\'') | (Self::Double, '"') => Self::None,
            _ => self,
        }
    }

    /// The variable that stands for a placeholder here. It is quoted whatever the quotation
    /// around it, so that its value is always one word.
    pub(crate) fn variable(self, placeholder: Placeholder) -> String {
        let sign = match self {
            Self::None => "",
            Self::Single => "'",
            Self::Double => r#"""#,
        };
        format!(r#"{sign}"${placeholder}"{sign}"#)
    }
}

/// Take a script apart into its text and the placeholders in it.
pub(crate) fn script_pieces(script: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut quoting = Quoting::default();
    let mut rest = script;
    while let Some((letter, after)) = take_char(rest) {
        if let Some((placeholder, after)) = take_placeholder(rest) {
            pieces.push(Piece::Text(mem::take(&mut text)));
            pieces.push(Piece::Variable(placeholder, quoting));
            rest = after;
            continue;
        }
        text.push(letter);
        rest = after;
        if letter == '\\' && quoting != Quoting::Single {
            let escaped = take_char(rest);
            text.extend(escaped.map(|(letter, _)| letter));
            rest = escaped.map(|(_, rest)| rest).unwrap_or_default();
        }
        quoting = quoting.after(letter);
    }
    pieces.push(Piece::Text(text));
    pieces
}

#[cfg(test)]
mod tests;
