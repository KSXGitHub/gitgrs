//! Laying out a text in the order in which it is read.
//!
//! egui shapes the letters of each word, and this puts the words where they belong.

use super::{Base, Controls, Paragraph, Run, is_rtl, mirrored};
use assembly::Assembly;
use egui::{
    Align, Galley, Mesh, Pos2, Rect,
    emath::GuiRounding as _,
    epaint::text::{FontsView, PlacedRow, Row, RowVisuals},
    pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
};
use letters::{Letter, Word, is_one_run, letters_to_left, letters_to_right};
use std::{ops::Range, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;
use wrap::{Line, Measured, Room, broken};

mod assembly;
mod letters;
mod wrap;

/// A part of the text that egui is asked to draw.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Piece {
    bytes: Range<usize>,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    /// Anything that is read from left to right.
    Left,
    /// Letters that are read from right to left.
    Right,
    /// A sign between such letters, which may have to be mirrored.
    Sign,
}

/// The format of the character that starts at a byte, or of the last one before it.
fn format_at(job: &LayoutJob, byte: usize) -> TextFormat {
    let mut sections = job.sections.iter().rev();
    let found = sections.find(|section| section.byte_range.start.0 <= byte);
    found
        .map(|section| section.format.clone())
        .unwrap_or_default()
}

/// A longer word is drawn letter by letter if it is not in one font. No language has one.
const LONGEST_WORD: usize = 64;

/// A part of the text that begins on a row of its own.
struct Section<'job> {
    paragraph: Paragraph<'job>,
    bytes: Range<usize>,
}

struct Arranger<'fonts, 'view, 'job> {
    fonts: &'fonts mut FontsView<'view>,
    job: &'job LayoutJob,
    assembly: Assembly<'job>,
    purpose: Purpose,
}

/// The pieces of a run, in the order in which they are read.
fn pieces(job: &LayoutJob, run: &Run) -> Vec<Piece> {
    if !run.is_rtl {
        return vec![Piece {
            bytes: run.bytes.clone(),
            kind: Kind::Left,
        }];
    }
    let text = job.text.get(run.bytes.clone()).unwrap_or_default();
    let mut pieces: Vec<Piece> = Vec::new();
    for (start, grapheme) in text.grapheme_indices(true) {
        let start = run.bytes.start.saturating_add(start);
        let end = start.saturating_add(grapheme.len());
        let is_letter = grapheme.chars().next().is_some_and(is_rtl);
        let kind = if is_letter { Kind::Right } else { Kind::Sign };
        let is_new_section = || {
            let mut sections = job.sections.iter();
            sections.any(|section| section.byte_range.start.0 == start)
        };
        match pieces.last_mut() {
            // Together, because such letters can be joined.
            Some(last) if is_letter && last.kind == kind && !is_new_section() => {
                last.bytes.end = end;
            }
            _ => pieces.push(Piece {
                bytes: start..end,
                kind,
            }),
        }
    }
    pieces
}

/// The part of a job that is about some bytes of its text.
fn part(job: &LayoutJob, bytes: &Range<usize>) -> LayoutJob {
    let mut part = LayoutJob {
        wrap: TextWrapping::no_max_width(),
        break_on_newline: false,
        round_output_to_gui: false,
        ..LayoutJob::default()
    };
    for section in &job.sections {
        let start = section.byte_range.start.0.max(bytes.start);
        let end = section.byte_range.end.0.min(bytes.end);
        if let Some(text) = job.text.get(start..end).filter(|text| !text.is_empty()) {
            part.append(text, 0.0, section.format.clone());
        }
    }
    part
}

impl Arranger<'_, '_, '_> {
    fn word(&mut self, piece: &Piece) -> Word {
        let text = self.job.text.get(piece.bytes.clone()).unwrap_or_default();
        let sign = text.chars().next().filter(|_| piece.kind == Kind::Sign);
        let job = match sign.filter(|sign| mirrored(*sign) != *sign) {
            Some(sign) => {
                let mut job = part(self.job, &(0..0));
                let format = format_at(self.job, piece.bytes.start);
                job.append(&mirrored(sign).to_string(), 0.0, format);
                job
            }
            None => part(self.job, &piece.bytes),
        };
        let galley = self.fonts.layout_job(job);
        let Some(row) = galley.rows.first() else {
            return Word::default();
        };
        let mut letters = match piece.kind {
            Kind::Right => letters_to_left(row, text, piece.bytes.start),
            Kind::Left | Kind::Sign => letters_to_right(row, text, piece.bytes.start),
        };
        if piece.kind == Kind::Sign {
            letters.iter_mut().for_each(Letter::turn);
        }
        Word {
            letters,
            size: row.size,
        }
    }

    /// The words of a line from left to right.
    fn words(&mut self, section: &Section<'_>, line: &Range<usize>) -> Vec<Word> {
        let start = section.bytes.start;
        let within = |byte: usize| byte.saturating_sub(start);
        let runs = section.paragraph.runs(within(line.start)..within(line.end));
        let mut words = Vec::new();
        for run in runs {
            let run = Run {
                bytes: start.saturating_add(run.bytes.start)..start.saturating_add(run.bytes.end),
                ..run
            };
            let pieces = pieces(self.job, &run).into_iter();
            let mut pieces: Vec<Piece> = pieces.flat_map(|piece| self.parts(piece)).collect();
            if run.is_rtl {
                pieces.reverse();
            }
            words.extend(pieces.iter().map(|piece| self.word(piece)));
        }
        words
    }

    /// Whether egui draws a piece with one font, and not with several or a picture of a letter.
    fn is_whole(&mut self, piece: &Piece) -> bool {
        let text = self.job.text.get(piece.bytes.clone()).unwrap_or_default();
        if piece.kind != Kind::Right || text.graphemes(true).nth(1).is_none() {
            return true;
        }
        let galley = self.fonts.layout_job(part(self.job, &piece.bytes));
        galley.rows.first().is_none_or(|row| is_one_run(row, text))
    }

    /// The parts of a word that egui draws one by one, in the order in which they are read. It
    /// puts them beside each other from left to right.
    fn parts(&mut self, piece: Piece) -> Vec<Piece> {
        if self.is_whole(&piece) {
            return vec![piece];
        }
        let text = self.job.text.get(piece.bytes.clone()).unwrap_or_default();
        let new = |bytes| Piece {
            bytes,
            kind: piece.kind,
        };
        let letters = text.grapheme_indices(true).map(|(start, letter)| {
            let start = piece.bytes.start.saturating_add(start);
            new(start..start.saturating_add(letter.len()))
        });
        let letters: Vec<Piece> = letters.collect();
        if letters.len() > LONGEST_WORD {
            return letters;
        }
        let mut parts: Vec<Piece> = Vec::new();
        for letter in letters {
            let joined = parts
                .last()
                .map(|last| new(last.bytes.start..letter.bytes.end));
            match joined.filter(|joined| self.is_whole(joined)) {
                Some(joined) => {
                    parts.pop();
                    parts.push(joined);
                }
                None => parts.push(letter),
            }
        }
        parts
    }

    /// The sign for what is left out. It is not in the text.
    fn ellipsis(&mut self, end: usize) -> Option<Word> {
        let sign = self.job.wrap.overflow_character?.to_string();
        let mut job = part(self.job, &(0..0));
        job.append(&sign, 0.0, format_at(self.job, end));
        let galley = self.fonts.layout_job(job);
        let row = galley.rows.first()?;
        Some(Word {
            letters: letters_to_right(row, &sign, usize::MAX),
            size: row.size,
        })
    }

    /// Break a paragraph where a row is full. There are at most `rows` rows.
    fn lines(&mut self, section: &Section<'_>, rows: usize, lead: f32) -> Vec<Line> {
        let width = self.job.wrap.max_width;
        let bytes = &section.bytes;
        let whole = Line {
            bytes: bytes.clone(),
            is_cut: false,
        };
        if width.is_infinite() || bytes.is_empty() {
            return vec![whole];
        }
        let words = self.words(section, bytes);
        let letters = words.iter().flat_map(|word| &word.letters);
        let mut measured: Vec<_> = letters
            .map(|letter| Measured {
                byte: letter.byte,
                width: letter.glyph.advance_width.abs(),
                is_space: letter.glyph.chr.is_whitespace(),
            })
            .collect();
        measured.sort_by_key(|letter| letter.byte);
        let total: f32 = measured.iter().map(|letter| letter.width).sum();
        // egui rounds what it says about the width.
        if lead + total <= width + 1.0 {
            return vec![whole];
        }
        let ellipsis = self.ellipsis(bytes.end).map_or(0.0, |word| word.size.x);
        let room = Room {
            lead,
            width,
            ellipsis: (self.job.wrap.max_rows != usize::MAX).then_some(ellipsis),
            rows,
        };
        broken(&measured, bytes.end, room)
    }

    fn row(&mut self, section: &Section<'_>, line: &Line, lead: f32) -> Row {
        let mut words = self.words(section, &line.bytes);
        let is_rtl = section.paragraph.is_rtl();
        let mut start = lead;
        if is_rtl && self.purpose == Purpose::Drawing {
            // The spaces at the end would move the row away from the edge that it begins at.
            let text = self.job.text.get(line.bytes.clone()).unwrap_or_default();
            let end = line.bytes.start.saturating_add(text.trim_end().len());
            let letters = words.iter().flat_map(|word| &word.letters);
            let spaces = letters.filter(|letter| letter.byte >= end);
            let spaces = spaces.map(|letter| letter.glyph.advance_width.abs());
            start -= spaces.sum::<f32>();
        }
        let ellipsis = self.ellipsis(line.bytes.end).filter(|_| line.is_cut);
        if is_rtl {
            words = ellipsis.into_iter().chain(words).collect();
        } else {
            words.extend(ellipsis);
        }
        let least_height = if words.is_empty() {
            self.height_at(line.bytes.start)
        } else {
            0.0
        };
        self.assembly.row(words, start, least_height)
    }

    /// How high a row without letters is.
    fn height_at(&mut self, byte: usize) -> f32 {
        let mut job = LayoutJob::default();
        job.append(" ", 0.0, format_at(self.job, byte));
        self.fonts.layout_job(job).size().y
    }

    /// Lay out a paragraph in at most `most` rows.
    fn rows(&mut self, section: &Section<'_>, most: usize, lead: f32) -> Vec<PlacedRow> {
        let lines = self.lines(section, most, lead);
        let leads = [lead].into_iter().chain(std::iter::repeat(0.0));
        let rows = lines.iter().zip(leads).map(|(line, lead)| PlacedRow {
            pos: Pos2::ZERO,
            row: Arc::new(self.row(section, line, lead)),
            ends_with_newline: false,
        });
        rows.collect()
    }
}

fn paragraphs(job: &LayoutJob) -> Vec<Section<'_>> {
    let new = |start: usize, text| Section {
        paragraph: Paragraph::new(text, Base::FirstLetter, Controls::Nothing),
        bytes: start..start.saturating_add(text.len()),
    };
    if !job.break_on_newline {
        return vec![new(0, &job.text)];
    }
    let mut start = 0_usize;
    let paragraphs = job.text.split('\n').map(|text| {
        let section = new(start, text);
        start = section.bytes.end.saturating_add(1);
        section
    });
    paragraphs.collect()
}

/// What a text is laid out for.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum Purpose {
    /// To be seen, in as many rows as there are already.
    Drawing,
    /// To have a cursor in it.
    Editing,
}

/// Lay a text out in the order in which it is read. `known` is what egui has made of it.
pub(super) fn arrange(
    fonts: &mut FontsView<'_>,
    known: &Galley,
    purpose: Purpose,
) -> Option<Galley> {
    let first = known.rows.first()?;
    let mut blank = (*first.row).clone();
    blank.glyphs.clear();
    blank.visuals = RowVisuals::default();
    // Something else can be at the start of the first row.
    let mut lead = first.glyphs.first().map_or(0.0, |glyph| glyph.pos.x);
    let most = match purpose {
        Purpose::Drawing => known.rows.len(),
        Purpose::Editing => known.job.wrap.max_rows,
    };
    let mut arranger = Arranger {
        fonts,
        job: &known.job,
        assembly: Assembly {
            job: &known.job,
            blank,
            pixels_per_point: known.pixels_per_point,
        },
        purpose,
    };
    let mut rows: Vec<PlacedRow> = Vec::new();
    for section in paragraphs(&known.job) {
        let room = most.saturating_sub(rows.len());
        if room == 0 {
            break;
        }
        if let Some(last) = rows.last_mut() {
            last.ends_with_newline = true;
        }
        rows.extend(arranger.rows(&section, room, lead));
        lead = 0.0;
    }
    let mut galley = stacked(known, rows);
    if purpose == Purpose::Editing {
        end_at_last_letter(&mut galley);
    }
    Some(galley)
}

/// Make each row as wide as the cursor at its end is from the left. egui takes the width of a
/// row for the place of that cursor, which is at the left if the last letter is read from right
/// to left.
fn end_at_last_letter(galley: &mut Galley) {
    for row in &mut galley.rows {
        let row = Arc::make_mut(&mut row.row);
        if let Some(last) = row.glyphs.last() {
            row.size.x = last.pos.x + last.advance_width;
        }
    }
}

/// Put rows below each other.
fn stacked(known: &Galley, mut rows: Vec<PlacedRow>) -> Galley {
    let mut galley = known.clone();
    // Nobody else has this job, so that it tells what is arranged already.
    galley.job = Arc::new((*known.job).clone());
    let mut top = 0.0;
    galley.rect = Rect::ZERO;
    galley.mesh_bounds = Rect::NOTHING;
    galley.num_vertices = 0;
    galley.num_indices = 0;
    for row in &mut rows {
        let left = match known.job.halign {
            Align::Min => 0.0,
            Align::Center => -row.size.x / 2.0,
            Align::Max => -row.size.x,
        };
        row.pos = pos2(left, top).round_to_pixels(known.pixels_per_point);
        top += row.size.y;
        galley.rect |= row.rect();
        let Mesh {
            vertices, indices, ..
        } = &row.visuals.mesh;
        galley.num_vertices = galley.num_vertices.saturating_add(vertices.len());
        galley.num_indices = galley.num_indices.saturating_add(indices.len());
        let bounds = row.visuals.mesh_bounds.translate(row.pos.to_vec2());
        galley.mesh_bounds |= bounds;
    }
    galley.rows = rows;
    galley
}
