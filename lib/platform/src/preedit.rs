use std::ops::Range;

#[cfg(test)]
mod tests;

/// The text that an input method is composing, before it is written.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Preedit {
    characters: Vec<char>,
    caret: usize,
}

/// A replacement of some characters, as the input method sends it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct PreeditChange<'text> {
    pub(crate) first: i32,
    pub(crate) length: i32,
    pub(crate) text: &'text str,
    pub(crate) caret: i32,
}

impl Preedit {
    /// Make the change. A change beyond the end of the text is cut short.
    pub(crate) fn apply(&mut self, change: PreeditChange<'_>) {
        let first = count(change.first);
        let after = first.saturating_add(count(change.length));
        let before = self.characters.iter().take(first);
        let rest = self.characters.iter().skip(after);
        self.characters = before
            .copied()
            .chain(change.text.chars())
            .chain(rest.copied())
            .collect();
        self.move_caret(change.caret);
    }

    pub(crate) fn move_caret(&mut self, caret: i32) {
        self.caret = count(caret).min(self.characters.len());
    }

    pub(crate) fn text(&self) -> String {
        self.characters.iter().collect()
    }

    /// Where the caret is, as the empty range of characters that egui expects.
    pub(crate) fn caret(&self) -> Range<usize> {
        self.caret..self.caret
    }
}

fn count(number: i32) -> usize {
    usize::try_from(number).unwrap_or_default()
}
