use egui::{
    Color32, Galley, Painter, Pos2, Rect, Shape, Stroke, epaint::text::PlacedRow, pos2,
    text::CharIndex, vec2,
};
use gitgrs_spelling::words;
use std::ops::Range;

/// The width of a wave of the underline, and its height.
const WAVE: f32 = 4.0;
const AMPLITUDE: f32 = 1.0;

/// A word of the message, in bytes and in characters.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Word {
    pub(super) bytes: Range<usize>,
    pub(super) characters: Range<usize>,
}

impl Word {
    pub(super) fn text<'text>(&self, text: &'text str) -> Option<&'text str> {
        text.get(self.bytes.clone())
    }

    /// Whether a cursor is in the word or at one of its ends.
    pub(super) fn touches(&self, cursor: usize) -> bool {
        self.characters.start <= cursor && cursor <= self.characters.end
    }
}

/// The words of the message that can be seen. They are only looked for again once the message
/// or what can be seen of it is another one.
#[derive(Debug, Default)]
pub(super) struct Passage {
    message: String,
    visible: Range<usize>,
    pub(super) words: Vec<Word>,
}

impl Passage {
    /// `visible` is in characters.
    pub(super) fn update(&mut self, message: &str, visible: Range<usize>) {
        if self.message == message && self.visible == visible {
            return;
        }
        message.clone_into(&mut self.message);
        self.words = find(message, &visible);
        self.visible = visible;
    }
}

fn find(message: &str, visible: &Range<usize>) -> Vec<Word> {
    let byte_of = |character| {
        let found = message.char_indices().nth(character);
        found.map(|(byte, _)| byte).unwrap_or(message.len())
    };
    let bytes = byte_of(visible.start)..byte_of(visible.end);
    let (mut byte, mut character) = (0, 0);
    let mut advance_to = |goal: usize| {
        let passed = message.get(byte..goal).unwrap_or_default();
        character = passed.chars().count().saturating_add(character);
        byte = goal;
        character
    };
    let words = words(message, bytes).into_iter();
    words
        .map(|bytes| Word {
            characters: advance_to(bytes.start)..advance_to(bytes.end),
            bytes,
        })
        .collect()
}

/// The rows of a message that can be seen.
pub(super) struct VisibleRows<'output> {
    /// Each with the character that it starts with.
    rows: Vec<(usize, &'output PlacedRow)>,
    pub(super) characters: Range<usize>,
    /// Where the message is drawn.
    origin: Pos2,
}

impl<'output> VisibleRows<'output> {
    /// The rows of a text that is drawn at `origin`.
    pub(super) fn find(galley: &'output Galley, origin: Pos2, clip: Rect) -> Self {
        let mut end: usize = 0;
        let rows = galley.rows.iter().map(|row| {
            let start = end;
            end = start.saturating_add(row.char_count_including_newline().0);
            (start, row)
        });
        let rows = rows.skip_while(|(_, row)| origin.y + row.max_y() < clip.top());
        let rows: Vec<_> = rows
            .take_while(|(_, row)| origin.y + row.min_y() < clip.bottom())
            .collect();
        let start = rows.first().map(|(start, _)| *start);
        let end = rows.last().map(|(start, row)| {
            let length = row.char_count_excluding_newline().0;
            start.saturating_add(length)
        });
        Self {
            rows,
            characters: start.unwrap_or_default()..end.unwrap_or_default(),
            origin,
        }
    }

    /// The parts of the rows that a word takes up, which is more than one if it is wrapped.
    fn places(&self, word: &Word) -> impl Iterator<Item = Rect> {
        self.rows.iter().filter_map(|(start, row)| {
            let length = row.char_count_excluding_newline().0;
            let from = word.characters.start.saturating_sub(*start);
            let to = word.characters.end.saturating_sub(*start).min(length);
            if from >= to {
                return None;
            }
            let edge = |column| row.pos.x + row.x_offset(CharIndex(column));
            let size = vec2(edge(to) - edge(from), row.height());
            let corner = self.origin + vec2(edge(from), row.pos.y);
            Some(Rect::from_min_size(corner, size))
        })
    }
}

/// Draw a wave under each of the words.
pub(super) fn paint(painter: &Painter, rows: &VisibleRows<'_>, words: &[&Word], colour: Color32) {
    let stroke = Stroke::new(1.0, colour);
    for place in words.iter().flat_map(|word| rows.places(word)) {
        painter.add(Shape::line(wave(place), stroke));
    }
}

fn wave(place: Rect) -> Vec<Pos2> {
    let middle = place.bottom() - 2.0 * AMPLITUDE;
    let mut points = vec![pos2(place.left(), middle + AMPLITUDE)];
    let mut offset = -AMPLITUDE;
    let mut position = place.left() + WAVE / 2.0;
    while position < place.right() {
        points.push(pos2(position, middle + offset));
        offset = -offset;
        position += WAVE / 2.0;
    }
    points.push(pos2(place.right(), middle));
    points
}

#[cfg(test)]
mod tests;
