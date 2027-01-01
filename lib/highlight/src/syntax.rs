//! Which syntax a file has.

use crate::{Source, languages};
use first_line::{take_interpreter, take_mode};
use std::sync::LazyLock;
use syntect::parsing::{SyntaxReference, SyntaxSet};

mod aliases;
mod file_name;
mod first_line;

/// The syntaxes that other people wrote.
static COLLECTION: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

#[derive(Clone, Copy, Debug)]
pub(crate) enum Syntax {
    Collected(&'static SyntaxReference),
    /// The index of a language in [`languages::ALL`].
    Described(usize),
}

impl Syntax {
    /// The syntax of a file by its first line or its name.
    pub(crate) fn of(source: &Source<'_>) -> Option<Self> {
        let first_line = source.first_line.trim_start_matches('\u{feff}');
        let name = source.path.file_name().unwrap_or_default();
        let name = name.to_string_lossy();
        let interpreted = || take_interpreter(first_line).and_then(Self::of_mode);
        // A script may be called what an extension is, such as `build`.
        let script = || interpreted().filter(|_| !name.contains('.'));
        let syntax = take_mode(first_line)
            .and_then(Self::of_mode)
            .or_else(script)
            .or_else(|| Self::of_shared_extension(&name, first_line))
            .or_else(|| Self::of_file_name(&name))
            .or_else(interpreted)
            .or_else(|| {
                COLLECTION
                    .find_syntax_by_first_line(first_line)
                    .map(Self::Collected)
            });
        syntax.filter(|syntax| syntax.name() != "Plain Text")
    }

    /// The syntax that an editor or an interpreter calls by this name.
    fn of_mode(mode: &str) -> Option<Self> {
        let known = aliases::MODES.iter().find(|(_, modes)| {
            modes
                .split_whitespace()
                .any(|known| known.eq_ignore_ascii_case(mode))
        });
        match known {
            Some((name, _)) => Self::named(name),
            None => Self::named(mode).or_else(|| Self::of_extension(mode)),
        }
    }

    fn named(name: &str) -> Option<Self> {
        let described = languages::ALL
            .iter()
            .position(|language| language.name.eq_ignore_ascii_case(name));
        let collected = || {
            let mut syntaxes = COLLECTION.syntaxes().iter();
            syntaxes.rfind(|syntax| syntax.name.eq_ignore_ascii_case(name))
        };
        let described = described.map(Self::Described);
        described.or_else(|| collected().map(Self::Collected))
    }

    fn name(self) -> &'static str {
        match self {
            Self::Collected(syntax) => &syntax.name,
            Self::Described(index) => languages::ALL
                .get(index)
                .map(|language| language.name)
                .unwrap_or_default(),
        }
    }

    /// The syntax and the set it belongs to.
    pub(crate) fn linked(self) -> Option<(&'static SyntaxSet, &'static SyntaxReference)> {
        match self {
            Self::Collected(syntax) => Some((&COLLECTION, syntax)),
            Self::Described(index) => {
                let set = languages::syntax_set(index)?;
                set.syntaxes().first().map(|syntax| (set, syntax))
            }
        }
    }
}

#[cfg(test)]
mod tests;
