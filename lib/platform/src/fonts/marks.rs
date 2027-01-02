//! Draws the letters with marks that the font of their family has only in part.
//!
//! epaint takes the font of a letter from its first character, and leaves out every mark that
//! this font lacks. Vietnamese is other words without them. What is done here is to draw such a
//! letter with a font that has all of it. The text stays as it is.

pub(super) use coverage::count_missing;

use super::{
    Wanted,
    face::{covers, missing_marks},
    rank::Spacing,
};
use crate::panics::caught;
use drawing::Painter;
use egui::{
    FontData, FontDefinitions, FontFamily,
    epaint::text::{
        FontInsert, FontPriority, GlyphRasterizer, GlyphRasterizerRequest, RasterizedGlyph,
    },
};
use std::{
    iter,
    sync::{Arc, Mutex, PoisonError},
};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

mod coverage;
mod drawing;

#[cfg(test)]
mod tests;

/// The most characters of a letter that the installed fonts are searched for. A longer one
/// belongs to no language.
const MOST_SEARCHED: usize = 8;

/// Where the fonts come from that are not among the ones of a family.
pub(crate) trait StandInSource: Send + Sync {
    /// Find a font that has all of what is wanted. `None` also while it is being searched for.
    fn stand_in(&self, wanted: Wanted) -> Option<FontInsert>;
}

struct MarkedLetters<Source> {
    definitions: FontDefinitions,
    stand_ins: Source,
    painter: Mutex<Painter>,
}

/// A font with the name that tells it from the others.
#[derive(Clone)]
struct NamedFont {
    name: String,
    data: Arc<FontData>,
}

/// Make the part that egui asks for every letter before it looks for a font.
pub(crate) fn mark_rasterizer(
    definitions: FontDefinitions,
    stand_ins: impl StandInSource + 'static,
) -> GlyphRasterizer {
    let letters = MarkedLetters {
        definitions,
        stand_ins,
        painter: Mutex::default(),
    };
    GlyphRasterizer::new("gitgrs marks", move |request| letters.draw(request))
        .with_priority(FontPriority::Highest)
}

/// Whether a letter has a mark that can be seen, and not just a choice between the shapes of
/// a character.
fn has_mark(letter: &str) -> bool {
    !letter.is_ascii()
        && letter.chars().any(|character| {
            is_combining_mark(character) && !coverage::is_variation_selector(character)
        })
}

/// The one character that a letter can be written as, if there is one.
fn composed(letter: &str) -> Option<char> {
    let mut characters = letter.nfc();
    let first = characters.next()?;
    characters.next().is_none().then_some(first)
}

impl<Source: StandInSource> MarkedLetters<Source> {
    /// `None` leaves the letter to egui.
    fn draw(&self, request: &GlyphRasterizerRequest<'_>) -> Option<RasterizedGlyph> {
        if !has_mark(request.cluster) {
            return None;
        }
        // The fonts are untrusted.
        caught(|| self.draw_marked(request)).ok().flatten()
    }

    fn draw_marked(&self, request: &GlyphRasterizerRequest<'_>) -> Option<RasterizedGlyph> {
        let letter = request.cluster;
        let usual = self.usual_font(request.family, letter);
        if usual.is_none() && !letter.starts_with(is_combining_mark) {
            // egui draws a box for it.
            return None;
        }
        let missing = |font: &NamedFont| missing_marks(&font.data, letter);
        if usual.as_ref().is_some_and(|font| missing(font) == 0) {
            return None;
        }
        let mut best: Option<(usize, NamedFont)> = None;
        for font in usual.into_iter().chain(self.others(request)) {
            let missing = missing(&font);
            if best.as_ref().is_none_or(|(least, _)| missing < *least) {
                best = Some((missing, font));
            }
            if missing == 0 {
                break;
            }
        }
        let mut painter = self.painter.lock().unwrap_or_else(PoisonError::into_inner);
        let size = request.font_size_px;
        match best {
            Some((missing, font)) => painter.draw(&font, letter.to_owned(), size, missing > 0),
            None => drawing::lone_box(size),
        }
    }

    /// The font that egui takes for a letter.
    fn usual_font(&self, family: &FontFamily, letter: &str) -> Option<NamedFont> {
        let first = letter.chars().next()?;
        self.family(family)
            .find(|font| covers(&font.data, first))
            .or_else(|| self.stand_in(family, &String::from(first)))
    }

    /// The fonts that have the first character of a letter, from the best to the worst.
    fn others(&self, request: &GlyphRasterizerRequest<'_>) -> impl Iterator<Item = NamedFont> {
        let (letter, family) = (request.cluster, request.family);
        let is_searched = letter.chars().nth(MOST_SEARCHED).is_none();
        // The same letter written as one character is drawn with the font that has this one.
        let composed = composed(letter).filter(|_| is_searched);
        let composed = composed.and_then(|one| self.stand_in(family, &String::from(one)));
        let whole = move || {
            let whole = is_searched.then(|| self.stand_in(family, letter));
            whole.flatten()
        };
        let bundled = self.definitions.font_data.keys();
        self.family(family)
            .chain(composed)
            .chain(iter::once_with(whole).flatten())
            .chain(bundled.filter_map(|name| self.font(name)))
            .filter(|font| {
                let first = letter.chars().next();
                first.is_some_and(|first| covers(&font.data, first))
            })
    }

    fn stand_in(&self, family: &FontFamily, text: &str) -> Option<NamedFont> {
        let wanted = Wanted::new(text, Spacing::of(family))?;
        let FontInsert { name, data, .. } = self.stand_ins.stand_in(wanted)?;
        let data = Arc::new(data);
        Some(NamedFont { name, data })
    }

    fn family(&self, family: &FontFamily) -> impl Iterator<Item = NamedFont> {
        let names = self.definitions.families.get(family).into_iter().flatten();
        names.filter_map(|name| self.font(name))
    }

    fn font(&self, name: &str) -> Option<NamedFont> {
        let data = self.definitions.font_data.get(name)?;
        Some(NamedFont {
            name: name.to_owned(),
            data: Arc::clone(data),
        })
    }
}
