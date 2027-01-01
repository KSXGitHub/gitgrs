//! What a terminal would show in the end for the output of a program.

use std::mem;

/// A text, and how its lines look.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Styled {
    /// Without any escape sequence.
    pub(super) text: String,
    lines: Vec<Vec<Run>>,
}

/// Some bytes of a line that look the same.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Run {
    pub(super) length: usize,
    pub(super) look: Look,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Look {
    pub(super) ink: Ink,
    pub(super) is_bold: bool,
    pub(super) is_underlined: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Ink {
    #[default]
    Plain,
    /// One of the eight colours that the theme decides about, and as many brighter ones.
    Named(u8),
    Exact([u8; 3]),
}

/// A sequence that starts with the escape character.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Escape<'text> {
    /// It changes the look. These are its numbers.
    Look(&'text str),
    Other,
}

/// The line that is being written.
#[derive(Default)]
struct Line {
    text: String,
    runs: Vec<Run>,
    /// Whether the next letter starts the line again.
    is_returned: bool,
}

impl Styled {
    pub(super) fn parse(output: &str) -> Self {
        let mut styled = Self::default();
        let mut line = Line::default();
        let mut look = Look::default();
        let mut rest = output;
        while let Some(first) = rest.chars().next() {
            let after = rest.strip_prefix(first).unwrap_or_default();
            rest = after;
            match first {
                '\u{1b}' => {
                    let (escape, after) = take_escape(after);
                    if let Escape::Look(numbers) = escape {
                        look.change(numbers);
                    }
                    rest = after;
                }
                '\n' => {
                    styled.end(mem::take(&mut line));
                    styled.text.push('\n');
                }
                '\r' => line.is_returned = true,
                '\t' => line.push(first, look),
                _ if first.is_control() => {}
                _ => line.push(first, look),
            }
        }
        styled.end(line);
        styled
    }

    fn end(&mut self, line: Line) {
        self.text.push_str(&line.text);
        self.lines.push(line.runs);
    }

    pub(super) fn runs(&self, line: usize) -> &[Run] {
        self.lines.get(line).map(Vec::as_slice).unwrap_or_default()
    }

    /// Whether anything looks different from plain text.
    pub(super) fn has_looks(&self) -> bool {
        let mut runs = self.lines.iter().flatten();
        runs.any(|run| run.look != Look::default())
    }
}

impl Line {
    fn push(&mut self, letter: char, look: Look) {
        if mem::take(&mut self.is_returned) {
            // A program that writes its progress replaces the whole line.
            *self = Self::default();
        }
        self.text.push(letter);
        let length = letter.len_utf8();
        match self.runs.last_mut().filter(|run| run.look == look) {
            Some(run) => run.length = run.length.saturating_add(length),
            None => self.runs.push(Run { length, look }),
        }
    }
}

impl Look {
    /// Apply the numbers of a sequence such as `1;31`.
    fn change(&mut self, numbers: &str) {
        let numbers = numbers.split([';', ':']);
        let numbers = numbers.map(str::parse::<u8>);
        let mut numbers = numbers.map(Result::unwrap_or_default);
        while let Some(number) = numbers.next() {
            match number {
                0 => *self = Self::default(),
                1 => self.is_bold = true,
                22 => self.is_bold = false,
                4 => self.is_underlined = true,
                24 => self.is_underlined = false,
                30..=37 => self.ink = Ink::Named(number.saturating_sub(30)),
                90..=97 => self.ink = Ink::Named(number.saturating_sub(82)),
                38 => self.ink = take_colour(&mut numbers).unwrap_or(self.ink),
                // The colour behind the text is left out, but its numbers mean nothing else.
                48 => drop(take_colour(&mut numbers)),
                39 => self.ink = Ink::Plain,
                _ => {}
            }
        }
    }
}

/// A colour that is given by its number of 256, or by its three parts.
fn take_colour(numbers: &mut impl Iterator<Item = u8>) -> Option<Ink> {
    match numbers.next()? {
        5 => Some(numbered(numbers.next()?)),
        2 => Some(Ink::Exact([
            numbers.next()?,
            numbers.next()?,
            numbers.next()?,
        ])),
        _ => None,
    }
}

/// After the 16 named colours come a cube with six steps on each side, and 24 greys.
fn numbered(number: u8) -> Ink {
    let step = |step: u8| match step {
        0 => 0,
        _ => step.saturating_mul(40).saturating_add(55),
    };
    let side = |number: u8, size: u8| step(number.checked_div(size).unwrap_or(0) % 6);
    match number {
        0..16 => Ink::Named(number),
        16..232 => {
            let place = number.saturating_sub(16);
            Ink::Exact([side(place, 36), side(place, 6), side(place, 1)])
        }
        232.. => {
            let grey = number
                .saturating_sub(232)
                .saturating_mul(10)
                .saturating_add(8);
            Ink::Exact([grey; 3])
        }
    }
}

/// The sequence behind an escape character, and the rest. One that does not end goes on to
/// the end.
fn take_escape(input: &str) -> (Escape<'_>, &str) {
    if let Some(inside) = input.strip_prefix('[') {
        let is_final = |letter: char| ('@'..='~').contains(&letter);
        let Some(end) = inside.find(is_final) else {
            return (Escape::Other, "");
        };
        let (numbers, rest) = inside.split_at_checked(end).unwrap_or((inside, ""));
        return match rest.strip_prefix('m') {
            Some(rest) => (Escape::Look(numbers), rest),
            None => (Escape::Other, skip_letter(rest)),
        };
    }
    if let Some(inside) = input.strip_prefix(']') {
        // The title of the window or a link, which ends with a bell or with another escape.
        let end = inside.find(['\u{7}', '\u{1b}']);
        let rest = end.and_then(|end| inside.get(end..)).unwrap_or_default();
        let rest = rest.strip_prefix("\u{1b}\\").unwrap_or(rest);
        return (Escape::Other, rest.strip_prefix('\u{7}').unwrap_or(rest));
    }
    if let Some(inside) = input.strip_prefix(['(', ')', '#', '%']) {
        return (Escape::Other, skip_letter(inside));
    }
    (Escape::Other, skip_letter(input))
}

fn skip_letter(input: &str) -> &str {
    let mut letters = input.chars();
    letters.next();
    letters.as_str()
}

#[cfg(test)]
mod tests;
