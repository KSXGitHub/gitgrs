//! Text with letters that are read from right to left, such as Hebrew and Arabic ones.
//!
//! egui draws each word of such a text, or each part in one font, in the right direction, but
//! puts them one after the other from left to right. The text itself stays in the order in which
//! it is read. Only where its letters are drawn changes, as the Unicode bidirectional algorithm
//! says.
//!
//! The characters that only control the direction are never obeyed. Somebody could use them to
//! show a text that is another one than git has.

pub(crate) use field::{Aid, copyable, fixed_field, line_field, link, page_field, prose};
pub(crate) use plugin::{Reordering, lay_out};
pub(crate) use row::{extents, hit};

use std::ops::Range;
use unicode_bidi::{
    BidiClass, BidiDataSource, HardcodedBidiData, Level, ParagraphBidiInfo, level::LTR_LEVEL,
};

mod field;
mod galley;
mod plugin;
mod row;

/// Pairs of signs of which each is drawn as the other one between letters that are read from
/// right to left.
const MIRRORED: [(char, char); 12] = [
    ('(', ')'),
    ('[', ']'),
    ('{', '}'),
    ('<', '>'),
    ('«', '»'),
    ('‹', '›'),
    ('≤', '≥'),
    ('⟨', '⟩'),
    ('⟦', '⟧'),
    ('⟪', '⟫'),
    ('「', '」'),
    ('（', '）'),
];

/// On which side a paragraph begins.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) enum Base {
    /// Always at the left, as a line of code does.
    #[default]
    Left,
    /// At the side from which its first letter is read.
    FirstLetter,
}

/// What a character that only controls the direction counts as.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Controls {
    /// A sign without a direction of its own, because it is drawn as a sign.
    Signs,
    /// Nothing at all, because it is not drawn.
    Nothing,
}

impl BidiDataSource for Controls {
    fn bidi_class(&self, character: char) -> BidiClass {
        if is_control(character) {
            return match self {
                Self::Signs => BidiClass::ON,
                Self::Nothing => BidiClass::BN,
            };
        }
        match HardcodedBidiData.bidi_class(character) {
            // The caller decides where a paragraph ends.
            BidiClass::B => BidiClass::WS,
            class => class,
        }
    }
}

/// Whether a character does nothing but change the direction of others.
pub(crate) fn is_control(character: char) -> bool {
    matches!(
        character,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}',
    )
}

/// Whether a letter is read from right to left.
fn is_rtl(character: char) -> bool {
    // The blocks with such letters.
    let is_candidate = matches!(
        u32::from(character),
        0x590..=0x8ff
            | 0xfb1d..=0xfdff
            | 0xfe70..=0xfefe
            | 0x1_0800..=0x1_0fff
            | 0x1_e800..=0x1_efff,
    );
    let is_strong = || {
        let class = HardcodedBidiData.bidi_class(character);
        matches!(class, BidiClass::R | BidiClass::AL)
    };
    is_candidate && !is_control(character) && is_strong()
}

/// Whether the order of a text on screen can be another one than that in memory. Most texts are
/// done with after a look at their bytes.
pub(crate) fn has_rtl(text: &str) -> bool {
    // The first byte of every letter that is read from right to left.
    let is_possible = |byte: u8| matches!(byte, 0xd6..=0xdf | 0xe0 | 0xef | 0xf0);
    text.bytes().any(is_possible) && text.chars().any(is_rtl)
}

/// What is drawn for a character between letters that are read from right to left.
pub(crate) fn mirrored(character: char) -> char {
    let mut pairs = MIRRORED.into_iter();
    let found = pairs.find_map(|(open, close)| match character {
        _ if character == open => Some(close),
        _ if character == close => Some(open),
        _ => None,
    });
    found.unwrap_or(character)
}

/// A text that is laid out in one direction, except for the parts that have another one.
pub(crate) struct Paragraph<'text>(ParagraphBidiInfo<'text>);

/// Letters beside each other with the same direction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Run {
    pub(crate) bytes: Range<usize>,
    pub(crate) is_rtl: bool,
}

impl<'text> Paragraph<'text> {
    pub(crate) fn new(text: &'text str, base: Base, controls: Controls) -> Self {
        let level = match base {
            Base::Left => Some(LTR_LEVEL),
            Base::FirstLetter => None,
        };
        let info = ParagraphBidiInfo::new_with_data_source(&controls, text, level);
        Self(info)
    }

    /// Whether the paragraph begins at the right.
    pub(crate) fn is_rtl(&self) -> bool {
        self.0.paragraph_level.is_rtl()
    }

    /// The runs of a line of the paragraph from left to right.
    pub(crate) fn runs(&self, line: Range<usize>) -> Vec<Run> {
        if line.is_empty() {
            return Vec::new();
        }
        let (levels, runs) = self.0.visual_runs(line);
        let runs = runs.into_iter().map(|bytes| Run {
            is_rtl: levels.get(bytes.start).is_some_and(Level::is_rtl),
            bytes,
        });
        runs.collect()
    }
}

#[cfg(test)]
mod tests;
