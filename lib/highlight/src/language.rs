//! Languages in a few words, for which the collection of syntaxes has none.
//!
//! A [`Language`] is a list of rules. Where several match at one place the first one wins, and
//! a match that starts earlier beats one that starts later.

use syntect::parsing::{ParseScopeError, Scope};

mod build;

/// What a part of a text is, which decides its colour.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Class {
    /// The colour of text that no rule matches.
    Plain,
    Comment,
    Keyword,
    Type,
    Function,
    Constant,
    Number,
    Text,
    Escape,
    Variable,
    Tag,
    Attribute,
}

/// A language as its users know it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Language {
    pub(crate) name: &'static str,
    /// The names and the extensions of its files, which spaces separate.
    pub(crate) files: &'static str,
    pub(crate) ignores_case: bool,
    pub(crate) rules: &'static [Rule],
}

/// How to find a part of a text. Every pattern is a regular expression, and the line it
/// searches ends with a line feed.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Rule {
    /// Any of the words, which spaces separate.
    Words(Class, &'static str),
    Match(Class, &'static str),
    /// A pattern whose groups have a class each, in their order.
    Groups(&'static [Class], &'static str),
    Region(Region),
    /// Other rules in the place of this one.
    All(&'static [Rule]),
    /// Every rule of the language, for code inside a text.
    Language,
    /// The region that this rule is inside of, so that it nests.
    Itself,
}

/// What lies between two patterns, on one line or on many.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Region {
    /// Of both ends and of what no rule inside matches. It replaces the class of the region
    /// around this one.
    class: Class,
    open: &'static str,
    /// The classes of the groups in `open`.
    heads: &'static [Class],
    close: &'static str,
    /// Where a rule and `close` match at one place, the rule wins.
    inside: &'static [Rule],
}

impl Class {
    fn scopes(self) -> Result<Vec<Scope>, ParseScopeError> {
        let name = match self {
            Self::Plain => return Ok(Vec::new()),
            Self::Comment => "comment",
            Self::Keyword => "keyword",
            Self::Type => "support.class",
            Self::Function => "entity.name.function",
            Self::Constant => "constant.language",
            Self::Number => "constant.numeric",
            Self::Text => "string",
            Self::Escape => "constant.character.escape",
            Self::Variable => "variable",
            Self::Tag => "entity.name.tag",
            Self::Attribute => "entity.other.attribute-name",
        };
        Scope::new(name).map(|scope| vec![scope])
    }
}

impl Rule {
    pub(crate) const fn region(
        class: Class,
        [open, close]: [&'static str; 2],
        inside: &'static [Self],
    ) -> Self {
        Self::headed(class, [open, close], &[], inside)
    }

    /// A region with parts of its opening in classes of their own.
    pub(crate) const fn headed(
        class: Class,
        [open, close]: [&'static str; 2],
        heads: &'static [Class],
        inside: &'static [Self],
    ) -> Self {
        Self::Region(Region {
            class,
            open,
            heads,
            close,
            inside,
        })
    }
}

#[cfg(test)]
mod tests;
