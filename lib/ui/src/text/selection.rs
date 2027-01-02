use super::{
    RowIndex,
    cells::{byte_at, cell_at},
};
use gitgrs_settings::TabWidth;
use std::{borrow::Cow, cmp::Ordering, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

/// A place in a text: a byte in one of its rows.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Place {
    pub(crate) row: RowIndex,
    pub(crate) byte: usize,
}

/// A part of a text that the user has selected.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Selection {
    /// What was selected by the press that it began with.
    origin: (Place, Place),
    /// What the pointer was over last.
    last: (Place, Place),
}

/// How much one step of a selection takes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Unit {
    #[default]
    Letter,
    Word,
    Row,
}

impl Unit {
    /// What is selected at a column of a row.
    pub(crate) fn at(
        self,
        text: &str,
        row: RowIndex,
        tab: TabWidth,
        column: f32,
    ) -> (Place, Place) {
        let place = |byte| Place { row, byte };
        let range = match self {
            Self::Letter => {
                let byte = byte_at(text, tab, column);
                byte..byte
            }
            Self::Word => word_at(text, tab, column),
            Self::Row => 0..text.len(),
        };
        (place(range.start), place(range.end))
    }
}

/// The word in a column, or what is between two words.
fn word_at(text: &str, tab: TabWidth, column: f32) -> Range<usize> {
    let cell = cell_at(text, tab, column);
    let byte = cell.map(|cell| cell.start).unwrap_or(text.len());
    let mut words = text.split_word_bound_indices().map(|(start, word)| {
        let end = start.saturating_add(word.len());
        start..end
    });
    words
        .find(|word| word.contains(&byte))
        .unwrap_or(byte..byte)
}

impl Selection {
    pub(crate) fn new(origin: (Place, Place)) -> Self {
        Self {
            origin,
            last: origin,
        }
    }

    pub(crate) fn extend(&mut self, to: (Place, Place)) {
        self.last = to;
    }

    pub(crate) fn start(&self) -> Place {
        self.origin.0.min(self.last.0)
    }

    pub(crate) fn end(&self) -> Place {
        self.origin.1.max(self.last.1)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.start() == self.end()
    }

    /// The bytes of a row that are selected, which has `length` of them. Nothing for a row
    /// outside of the selection.
    pub(crate) fn in_row(&self, row: RowIndex, length: usize) -> Option<Range<usize>> {
        let (start, end) = (self.start(), self.end());
        let from = match row.cmp(&start.row) {
            Ordering::Less => return None,
            Ordering::Equal => start.byte,
            Ordering::Greater => 0,
        };
        let to = match row.cmp(&end.row) {
            Ordering::Less => length,
            Ordering::Equal => end.byte,
            Ordering::Greater => return None,
        };
        Some(from.min(length)..to.min(length))
    }

    /// The selected text, where `text` returns that of a row, or nothing for a row to skip.
    pub(crate) fn text<'text>(&self, text: impl Fn(RowIndex) -> Option<Cow<'text, str>>) -> String {
        let mut selected = String::new();
        let rows = (self.start().row.0..=self.end().row.0).map(RowIndex);
        let rows = rows.filter_map(|row| Some((row, text(row)?)));
        for (index, (row, text)) in rows.enumerate() {
            if index > 0 {
                selected.push('\n');
            }
            let range = self.in_row(row, text.len()).unwrap_or_default();
            selected.push_str(text.get(range).unwrap_or_default());
        }
        selected
    }
}

#[cfg(test)]
mod tests;
