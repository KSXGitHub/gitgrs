use super::super::row::sides;
use egui::{
    Rect, Vec2,
    epaint::{
        Vertex,
        text::{Glyph, Row, UvRect},
    },
    pos2,
};
use unicode_segmentation::UnicodeSegmentation;

/// A character, and what is drawn for it.
pub(super) struct Letter {
    /// Where it is in the text.
    pub(super) byte: usize,
    pub(super) glyph: Glyph,
    pub(super) quads: Vec<[Vertex; 4]>,
}

/// A piece that is laid out.
#[derive(Default)]
pub(super) struct Word {
    pub(super) letters: Vec<Letter>,
    pub(super) size: Vec2,
}

impl Letter {
    pub(super) fn moved(mut self, by: Vec2) -> Self {
        self.glyph.pos += by;
        let corners = self.quads.iter_mut().flatten();
        corners.for_each(|corner| corner.pos += by);
        self
    }

    /// The room of the letter between two heights.
    pub(super) fn place(&self, top: f32, bottom: f32) -> Rect {
        let (left, right) = sides(&self.glyph);
        Rect::from_min_max(pos2(left, top), pos2(right, bottom))
    }

    /// Have a sign begin at its right edge.
    pub(super) fn turn(&mut self) {
        self.glyph.pos.x += self.glyph.advance_width;
        self.glyph.advance_width = -self.glyph.advance_width;
    }
}

/// What the mesh of a row has for one of its glyphs.
fn quad(row: &Row, glyph: &Glyph) -> Option<[Vertex; 4]> {
    if glyph.uv_rect.is_nothing() {
        return None;
    }
    let start = usize::try_from(glyph.first_vertex).ok()?;
    let vertices = row.visuals.mesh.vertices.get(start..)?;
    vertices.first_chunk().copied()
}

fn with_character(mut glyph: Glyph, character: char) -> Glyph {
    glyph.chr = character;
    glyph
}

/// The letters of a word that is read from left to right. egui has a glyph for each character.
pub(super) fn letters_to_right(row: &Row, text: &str, start: usize) -> Vec<Letter> {
    let characters = text.char_indices().zip(&row.glyphs);
    let letters = characters.map(|((byte, character), glyph)| Letter {
        byte: start.saturating_add(byte),
        glyph: with_character(*glyph, character),
        quads: quad(row, glyph).into_iter().collect(),
    });
    letters.collect()
}

/// Whether egui has shaped a word that is read from right to left at once.
///
/// What it draws last is the first letter, with all of its glyphs. After that come glyphs without
/// a width for the rest of the characters. Where there are several parts, that is so for the
/// last one only, which begins later in the word.
pub(super) fn is_one_run(row: &Row, text: &str) -> bool {
    let is_nothing = |glyph: &&Glyph| glyph.advance_width == 0.0 && glyph.uv_rect.is_nothing();
    let rest = row.glyphs.iter().rev().take_while(is_nothing).count();
    let Some(begun) = text.chars().count().checked_sub(rest) else {
        return false;
    };
    let first = text.chars().next();
    let drawn = row.glyphs.iter().rev().skip(rest);
    let of_first = drawn.take_while(|glyph| Some(glyph.chr) == first);
    let is_rest = text
        .chars()
        .rev()
        .zip(row.glyphs.iter().rev())
        .take(rest)
        .all(|(character, glyph)| character == glyph.chr);
    begun > 0 && begun <= of_first.count() && is_rest
}

/// The letters of a word that is read from right to left, in the order in which they are read.
///
/// egui has its glyphs from left to right, and not one for each character: letters can be joined
/// to one glyph, and more without a width follow that mean nothing.
pub(super) fn letters_to_left(row: &Row, text: &str, start: usize) -> Vec<Letter> {
    let Some(mut nothing) = row.glyphs.first().copied() else {
        return Vec::new();
    };
    nothing.advance_width = 0.0;
    nothing.uv_rect = UvRect::default();
    let mut letters: Vec<Letter> = text
        .char_indices()
        .map(|(byte, character)| Letter {
            byte: start.saturating_add(byte),
            glyph: with_character(nothing, character),
            quads: Vec::new(),
        })
        .collect();
    let mut next = 0_usize;
    let mut current = None;
    for glyph in row.glyphs.iter().rev() {
        if glyph.advance_width > 0.0 {
            let mut rest = letters.iter().enumerate().skip(next);
            let found = rest.find(|(_, letter)| letter.glyph.chr == glyph.chr);
            current = found.map(|(index, _)| index).or(current).or(Some(0));
            next = current.unwrap_or_default().saturating_add(1);
        }
        let Some(letter) = current.and_then(|index| letters.get_mut(index)) else {
            continue;
        };
        if glyph.advance_width > 0.0 {
            letter.glyph.advance_width += glyph.advance_width;
            letter.glyph.uv_rect = glyph.uv_rect;
        }
        letter.quads.extend(quad(row, glyph));
    }
    share_widths(&mut letters, text, row.size.x);
    letters
}

/// Give every letter its part of the width of the glyph that it is in, from the right on.
fn share_widths(letters: &mut [Letter], text: &str, width: f32) {
    let starts = text.graphemes(true).flat_map(|grapheme| {
        let characters = grapheme.chars().enumerate();
        characters.map(|(index, _)| index == 0)
    });
    let starts: Vec<bool> = starts.collect();
    let widths: Vec<f32> = letters
        .iter()
        .map(|letter| letter.glyph.advance_width)
        .collect();
    let mut right = width;
    let mut share = 0.0;
    for (index, letter) in letters.iter_mut().enumerate() {
        if letter.glyph.advance_width > 0.0 {
            // What comes after it without a width of its own is in the same glyph.
            let after = widths.iter().skip(index).skip(1);
            let joined = after.take_while(|width| **width == 0.0).count();
            let starts = starts.iter().skip(index).take(joined.saturating_add(1));
            let sharing = starts.filter(|is_start| **is_start).count().max(1);
            share = letter.glyph.advance_width / sharing as f32;
        }
        let is_start = starts.get(index).copied().unwrap_or_default();
        let width = if is_start { share } else { 0.0 };
        letter.glyph.pos.x = right;
        letter.glyph.advance_width = -width;
        right -= width;
    }
}
