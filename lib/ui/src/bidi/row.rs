//! Where the letters of a laid out row are.
//!
//! A letter that is read from right to left has its right edge as its position and a negative
//! width, so that what egui takes for the left edge is the side on which the cursor stands before
//! the letter.

use egui::{
    Galley, Rect, Vec2,
    epaint::text::{Glyph, PlacedRow, Row},
    pos2,
    text::CCursor,
};
use std::ops::Range;

/// Where a letter is, from left to right.
pub(super) fn sides(glyph: &Glyph) -> (f32, f32) {
    let (start, end) = (glyph.pos.x, glyph.pos.x + glyph.advance_width);
    (start.min(end), start.max(end))
}

/// The places that some characters of a row take up, as few as possible.
pub(crate) fn extents(row: &Row, characters: Range<usize>) -> Vec<(f32, f32)> {
    let glyphs = row.glyphs.get(characters).unwrap_or_default();
    let mut places: Vec<_> = glyphs.iter().map(sides).collect();
    places.sort_by(|one, other| one.0.total_cmp(&other.0));
    let mut joined: Vec<(f32, f32)> = Vec::new();
    for (left, right) in places {
        match joined.last_mut() {
            Some(last) if left <= last.1 + 1.0 => last.1 = last.1.max(right),
            _ => joined.push((left, right)),
        }
    }
    joined
}

/// The column of a row that is nearest to a distance from its left edge.
fn column_at(row: &Row, place: f32) -> usize {
    let distance = |glyph: &Glyph| {
        let (left, right) = sides(glyph);
        (left - place).max(place - right).max(0.0)
    };
    let glyphs = row.glyphs.iter().enumerate();
    let drawn = glyphs.filter(|(_, glyph)| glyph.advance_width != 0.0);
    let nearest = drawn.min_by(|(_, one), (_, other)| distance(one).total_cmp(&distance(other)));
    let Some((index, glyph)) = nearest else {
        return 0;
    };
    let middle = glyph.pos.x + glyph.advance_width / 2.0;
    let is_before = (place < middle) == (glyph.advance_width > 0.0);
    if is_before {
        return index;
    }
    // The marks of a letter stay with it.
    let rest = row.glyphs.iter().skip(index).skip(1);
    let marks = rest.take_while(|glyph| glyph.advance_width == 0.0).count();
    index.saturating_add(1).saturating_add(marks)
}

/// The cursor that is nearest to a point of a text.
pub(crate) fn hit(galley: &Galley, point: Vec2) -> CCursor {
    let mut start = 0_usize;
    let mut nearest = (f32::INFINITY, CCursor::default());
    for row in &galley.rows {
        let distance = (row.min_y() - point.y).max(point.y - row.max_y()).max(0.0);
        if distance < nearest.0 {
            let column = column_at(row, point.x - row.pos.x);
            let cursor = CCursor {
                index: start.saturating_add(column).into(),
                prefer_next_row: column < row.glyphs.len(),
            };
            nearest = (distance, cursor);
        }
        start = start.saturating_add(row.char_count_including_newline().0);
    }
    nearest.1
}

/// The character that is drawn at a point of a text.
pub(super) fn over(galley: &Galley, point: Vec2) -> Option<usize> {
    let mut start = 0_usize;
    for row in &galley.rows {
        let across = point.x - row.pos.x;
        let is_there = |glyph: &Glyph| {
            let (left, right) = sides(glyph);
            left <= across && across < right
        };
        if row.min_y() <= point.y && point.y < row.max_y() {
            let column = row.glyphs.iter().position(is_there)?;
            return Some(start.saturating_add(column));
        }
        start = start.saturating_add(row.char_count_including_newline().0);
    }
    None
}

/// Where the cursor stands in a row before the character in a column, or after the last one.
fn edge(row: &Row, column: usize) -> f32 {
    let last = || {
        let last = row.glyphs.last();
        last.map(|glyph| glyph.pos.x + glyph.advance_width)
    };
    let before = row.glyphs.get(column).map(|glyph| glyph.pos.x);
    before.or_else(last).unwrap_or_default()
}

/// Where a cursor stands.
pub(super) fn caret(galley: &Galley, cursor: CCursor) -> Rect {
    let place = galley.layout_from_cursor(cursor);
    let Some(row) = galley.rows.get(place.row) else {
        return Rect::ZERO;
    };
    let left = row.pos.x + edge(row, place.column.0);
    Rect::from_min_max(pos2(left, row.min_y()), pos2(left, row.max_y()))
}

/// The places that some characters of a text take up.
pub(super) fn places(galley: &Galley, characters: Range<usize>) -> Vec<Rect> {
    let mut start = 0_usize;
    let mut places = Vec::new();
    for row in &galley.rows {
        let length = row.glyphs.len();
        let from = characters.start.saturating_sub(start).min(length);
        let to = characters.end.saturating_sub(start).min(length);
        places.extend(place_in(row, from..to));
        start = start.saturating_add(row.char_count_including_newline().0);
    }
    places
}

fn place_in(row: &PlacedRow, characters: Range<usize>) -> impl Iterator<Item = Rect> {
    let extents = extents(row, characters).into_iter();
    extents.map(|(left, right)| {
        let corner = pos2(row.pos.x + left, row.min_y());
        Rect::from_min_max(corner, pos2(row.pos.x + right, row.max_y()))
    })
}
