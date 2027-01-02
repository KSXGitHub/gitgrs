use std::ops::Range;

/// A row that is not laid out yet.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Line {
    pub(super) bytes: Range<usize>,
    /// Whether the text goes on beyond it, which an ellipsis says.
    pub(super) is_cut: bool,
}

/// A character that may have to go to the next row.
#[derive(Clone, Copy, Debug)]
pub(super) struct Measured {
    pub(super) byte: usize,
    pub(super) width: f32,
    pub(super) is_space: bool,
}

/// How much room the rows have.
#[derive(Clone, Copy, Debug)]
pub(super) struct Room {
    /// What something else takes up at the start of the first row.
    pub(super) lead: f32,
    pub(super) width: f32,
    /// How wide the ellipsis is that the last row ends with if there is more text, if it is to
    /// have one. Otherwise the last row takes the rest, however long that is.
    pub(super) ellipsis: Option<f32>,
    /// How many rows there are at most.
    pub(super) rows: usize,
}

/// The word that a row may end before.
#[derive(Clone, Copy, Debug)]
struct Word {
    start: usize,
    width: f32,
}

/// The row that is being filled.
struct Filling {
    start: usize,
    width: f32,
    word: Option<Word>,
}

impl Filling {
    /// End the row before its last word, or before this character if it has one word.
    fn end(&mut self, next: Measured) -> Line {
        let here = Word {
            start: next.byte,
            width: 0.0,
        };
        let word = self.word.take().unwrap_or(here);
        let line = Line {
            bytes: self.start..word.start,
            is_cut: false,
        };
        (self.start, self.width) = (word.start, word.width);
        line
    }
}

/// Break a text with these characters, which ends at byte `end`.
pub(super) fn broken(characters: &[Measured], end: usize, room: Room) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut filling = Filling {
        start: characters.first().map_or(end, |first| first.byte),
        width: room.lead,
        word: None,
    };
    let mut is_after_space = false;
    for &next in characters {
        if is_after_space && !next.is_space {
            filling.word = Some(Word {
                start: next.byte,
                width: 0.0,
            });
        }
        is_after_space = next.is_space;
        let is_last = lines.len().saturating_add(1) >= room.rows;
        let ellipsis = room.ellipsis.filter(|_| is_last);
        let limit = room.width - ellipsis.unwrap_or_default();
        let fits = next.is_space || next.byte == filling.start;
        let is_full = !fits && filling.width + next.width > limit;
        if is_full && ellipsis.is_some() {
            lines.push(Line {
                bytes: filling.start..next.byte,
                is_cut: true,
            });
            return lines;
        }
        if is_full && !is_last {
            lines.push(filling.end(next));
        }
        filling.width += next.width;
        if let Some(word) = &mut filling.word {
            word.width += next.width;
        }
    }
    lines.push(Line {
        bytes: filling.start..end,
        is_cut: false,
    });
    lines
}
