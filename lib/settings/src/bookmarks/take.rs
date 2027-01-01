//! Pieces of an XML file. Each is offered a text and either consumes a prefix and hands back
//! the remainder, or declines.

/// What stands between a `<` and its `>`.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Markup<'text> {
    /// The start of an element, which may be its end as well.
    Start {
        name: &'text str,
        attributes: Vec<Attribute<'text>>,
    },
    /// The end of an element, a comment, a declaration or an instruction.
    Other,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Attribute<'text> {
    pub(super) name: &'text str,
    /// As it is spelled in the file.
    value: &'text str,
}

/// What the markup without attributes starts with, and what it ends with.
const ENCLOSED: [(&str, &str); 5] = [
    ("<!--", "-->"),
    ("<![CDATA[", "]]>"),
    ("<?", "?>"),
    ("<!", ">"),
    ("</", ">"),
];

/// The characters that have a name in every XML file.
const ENTITIES: [(&str, char); 5] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
];

impl Markup<'_> {
    /// The attributes, if this is the start of an element of that name.
    pub(super) fn attributes_of(&self, element: &str) -> Option<&[Attribute<'_>]> {
        match self {
            Self::Start { name, attributes } if *name == element => Some(attributes),
            _ => None,
        }
    }
}

impl Attribute<'_> {
    pub(super) fn text(&self) -> String {
        let mut text = String::with_capacity(self.value.len());
        let mut rest = self.value;
        while let Some((letter, after)) = take_entity(rest).or_else(|| take_letter(rest)) {
            text.push(letter);
            rest = after;
        }
        text
    }
}

/// Everything before the next markup, which may be nothing.
pub(super) fn take_text(input: &str) -> (&str, &str) {
    let end = input.find('<').unwrap_or(input.len());
    input.split_at_checked(end).unwrap_or((input, ""))
}

pub(super) fn take_markup(input: &str) -> Option<(Markup<'_>, &str)> {
    let mut enclosed = ENCLOSED.iter();
    let opened = enclosed.find_map(|(open, close)| Some((input.strip_prefix(open)?, close)));
    match opened {
        Some((inside, close)) => Some((Markup::Other, inside.split_once(close)?.1)),
        None => take_start(input),
    }
}

fn take_start(input: &str) -> Option<(Markup<'_>, &str)> {
    let (name, mut rest) = take_name(input.strip_prefix('<')?)?;
    let mut attributes = Vec::new();
    while let Some((attribute, after)) = take_attribute(rest) {
        attributes.push(attribute);
        rest = after;
    }
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('/').unwrap_or(rest).strip_prefix('>')?;
    Some((Markup::Start { name, attributes }, rest))
}

fn take_attribute(input: &str) -> Option<(Attribute<'_>, &str)> {
    let (name, rest) = take_name(input.trim_start())?;
    let rest = rest.trim_start().strip_prefix('=')?.trim_start();
    let quote = ['"', '\'']
        .into_iter()
        .find(|quote| rest.starts_with(*quote))?;
    let (value, rest) = rest.strip_prefix(quote)?.split_once(quote)?;
    Some((Attribute { name, value }, rest))
}

fn take_name(input: &str) -> Option<(&str, &str)> {
    let is_end = |letter: char| letter.is_whitespace() || r#"<>/="'"#.contains(letter);
    let end = input.find(is_end).unwrap_or(input.len());
    input
        .split_at_checked(end)
        .filter(|(name, _)| !name.is_empty())
}

fn take_letter(input: &str) -> Option<(char, &str)> {
    let letter = input.chars().next()?;
    Some((letter, input.strip_prefix(letter)?))
}

/// A character that is spelled as `&name;`, `&#10;` or `&#x0a;`.
fn take_entity(input: &str) -> Option<(char, &str)> {
    let (name, rest) = input.strip_prefix('&')?.split_once(';')?;
    let letter = match name.strip_prefix('#') {
        Some(number) => letter_of_number(number)?,
        None => ENTITIES.iter().find(|(known, _)| *known == name)?.1,
    };
    Some((letter, rest))
}

fn letter_of_number(number: &str) -> Option<char> {
    let number = match number.strip_prefix('x') {
        Some(digits) => u32::from_str_radix(digits, 16),
        None => number.parse(),
    };
    char::from_u32(number.ok()?)
}
