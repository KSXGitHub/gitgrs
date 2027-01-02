use unicode_normalization::{
    UnicodeNormalization,
    char::{compose, is_combining_mark},
};

/// Count the marks of a letter that are not seen when a font with these characters draws it. The shaper joins a
/// letter with a mark if the font has the two as one character, and then with the next one.
pub(in crate::fonts) fn count_missing(letter: &str, covers: impl Fn(char) -> bool) -> usize {
    let mut joined: Option<char> = None;
    let mut missing = 0_usize;
    for character in letter.nfd() {
        let whole = joined
            .and_then(|before| compose(before, character))
            .filter(|whole| covers(*whole));
        if whole.is_some() {
            joined = whole;
        } else if !is_combining_mark(character) {
            joined = Some(character);
        } else if !is_variation_selector(character) && !covers(character) {
            missing = missing.saturating_add(1);
        }
    }
    missing
}

/// Such a character chooses a shape of the one before it, and is never seen itself.
pub(super) fn is_variation_selector(character: char) -> bool {
    matches!(character, '\u{180b}'..='\u{180d}' | '\u{180f}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
}
