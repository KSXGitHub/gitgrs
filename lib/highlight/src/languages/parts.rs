//! Rules that several languages share.

use crate::language::{Class, Rule};

pub(super) const HASH_COMMENT: Rule = Rule::Match(Class::Comment, "#.*");
pub(super) const SLASH_COMMENT: Rule = Rule::Match(Class::Comment, "//.*");
/// The comments of C.
pub(super) const C_COMMENT: Rule = Rule::All(&[
    SLASH_COMMENT,
    Rule::region(Class::Comment, [r"/\*", r"\*/"], &[]),
]);
/// The comments of Rust, which nest.
pub(super) const NESTED_COMMENT: Rule = Rule::All(&[
    SLASH_COMMENT,
    Rule::region(Class::Comment, [r"/\*", r"\*/"], &[Rule::Itself]),
]);

/// Where a text starts, and where it or its line ends.
pub(super) const QUOTES: [&str; 2] = [r#"""#, r#""|\n"#];
/// Where a text starts and ends that may have line breaks.
pub(super) const LONG_QUOTES: [&str; 2] = [r#"""#; 2];

pub(super) const ESCAPE: Rule = Rule::Match(Class::Escape, r"\\.");
pub(super) const TEXT: Rule = Rule::region(Class::Text, QUOTES, &[ESCAPE]);
pub(super) const QUOTED_TEXT: Rule = Rule::region(Class::Text, ["'", "'|\n"], &[ESCAPE]);
/// A text that may have line breaks.
pub(super) const LONG_TEXT: Rule = Rule::region(Class::Text, LONG_QUOTES, &[ESCAPE]);
/// Two quotes inside of a text that stand for one.
pub(super) const DOUBLED_QUOTE: Rule = Rule::Match(Class::Escape, r#""""#);
pub(super) const TRIPLE_TEXT: Rule = Rule::region(Class::Text, [r#"""""#, r#"""""#], &[ESCAPE]);

/// A number with any suffix. An exponent with a sign counts as two numbers.
pub(super) const NUMBER: Rule = Rule::Match(Class::Number, r"\b[0-9]\w*(?:\.[0-9]\w*)*");
/// The name of what is called. The bracket is left for the rule that looks for its pair.
pub(super) const CALL: Rule = Rule::Match(Class::Function, r"\b[A-Za-z_]\w*(?=\s*\()");
/// A name that starts with a capital letter.
pub(super) const CAPITALISED: Rule = Rule::Match(Class::Type, r"\b[A-Z]\w*");
/// A name before a colon.
pub(super) const LABEL: Rule = Rule::Groups(&[Class::Attribute], r"\b([A-Za-z_]\w*)\s*:");
/// A name with hyphens, whose parts are no keywords.
pub(super) const HYPHENATED: Rule = Rule::Match(Class::Plain, r"\b\w+(?:-\w+)+");
/// A line for the preprocessor of C up to its first argument.
pub(super) const DIRECTIVE: Rule = Rule::All(&[
    Rule::Groups(
        &[Class::Keyword, Class::Text],
        r"^\s*(#\s*include)\s+(<[^>\n]*>)",
    ),
    Rule::Match(
        Class::Keyword,
        r"^\s*#\s*(?:define|undef|include|include_next|if|ifdef|ifndef|elif|elifdef|else|endif|error|warning|pragma|line)\b",
    ),
]);

/// Code in round brackets inside of a region of code.
pub(super) const ROUND: Rule = Rule::region(
    Class::Plain,
    [r"\(", r"\)"],
    &[Rule::Itself, Rule::Language],
);
/// Code in curly brackets inside of a region of code.
pub(super) const CURLY: Rule = Rule::region(
    Class::Plain,
    [r"\{", r"\}"],
    &[Rule::Itself, Rule::Language],
);
