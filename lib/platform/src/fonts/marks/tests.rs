use super::{MOST_SEARCHED, StandInSource, count_missing, has_mark, mark_rasterizer};
use crate::fonts::{InstalledFonts, Wanted, rank::Spacing, tests::font_of_egui};
use egui::{
    Color32, ColorImage, Context, Event, FontDefinitions, FontFamily, FontId, Key, Modifiers,
    OutputCommand, Pos2, RawInput,
    epaint::text::{FontInsert, Fonts, Galley, GlyphRasterizer, TextOptions},
    pos2, vec2,
};
use pretty_assertions::assert_eq;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use unicode_normalization::UnicodeNormalization;

/// A mark that no font here has.
const IN_NO_FONT: char = '\u{1ab0}';

const VIETNAMESE: [char; 10] = ['ê', 'ế', 'ẹ', 'ệ', 'ư', 'ữ', 'â', 'ẫ', 'ơ', 'ợ'];

/// Make a font that has the letters without marks, and a picture of its own for each letter
/// of Vietnamese. It is Hack with another table of characters.
fn vietnamese() -> Vec<u8> {
    let letters = ('a'..='z').zip(68..);
    let glyphs: BTreeMap<_, _> = letters.chain(VIETNAMESE.into_iter().zip(200..)).collect();
    with_characters(&font_of_egui("Hack"), &glyphs)
}

/// Put another table of characters at the end of a font.
/// <https://learn.microsoft.com/en-us/typography/opentype/spec/cmap>
fn with_characters(font: &[u8], glyphs: &BTreeMap<char, u32>) -> Vec<u8> {
    let count = u32::try_from(glyphs.len()).unwrap();
    // The version and the number of tables, then the platform, its encoding and the offset.
    let mut table: Vec<u8> = [0_u16, 1, 3, 10, 0, 12, 12, 0]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect();
    table.extend(
        [count.strict_mul(12).strict_add(16), 0, count]
            .into_iter()
            .flat_map(u32::to_be_bytes),
    );
    for (character, glyph) in glyphs {
        let group = [u32::from(*character), u32::from(*character), *glyph];
        table.extend(group.into_iter().flat_map(u32::to_be_bytes));
    }
    let mut font = font.to_vec();
    let entry = font.array_windows().position(|tag| tag == b"cmap").unwrap();
    let place = [font.len(), table.len()].map(|number| u32::try_from(number).unwrap());
    let place = place.into_iter().flat_map(u32::to_be_bytes);
    // The tag and a checksum come before the offset and the length.
    font.iter_mut()
        .skip(entry.strict_add(8))
        .zip(place)
        .for_each(|(old, new)| *old = new);
    font.extend(table);
    font
}

/// Hack has the five tone marks of Vietnamese, and no letter with two marks. Ubuntu has no marks.
fn hack() -> Vec<u8> {
    font_of_egui("Hack")
}

fn installed<const COUNT: usize>(fonts: [Vec<u8>; COUNT]) -> InstalledFonts {
    InstalledFonts::new(|database| {
        fonts
            .into_iter()
            .for_each(|font| database.load_font_data(font));
    })
}

/// The fonts of a window whose interface is set in Ubuntu.
fn fonts(provider: InstalledFonts) -> Fonts {
    let definitions = FontDefinitions::default();
    let provider = Arc::new(provider);
    let mut fonts = Fonts::new(TextOptions::default(), definitions.clone())
        .with_font_providers(vec![Arc::<InstalledFonts>::clone(&provider)]);
    fonts.set_glyph_rasterizers(vec![mark_rasterizer(definitions, provider)]);
    fonts
}

impl StandInSource for Arc<InstalledFonts> {
    fn stand_in(&self, wanted: Wanted) -> Option<FontInsert> {
        InstalledFonts::stand_in(self, wanted)
    }
}

fn lay_out(fonts: &mut Fonts, text: &str, family: FontFamily) -> Arc<Galley> {
    let id = FontId::new(14.0, family);
    let mut view = fonts.with_pixels_per_point(1.0);
    view.layout_no_wrap(text.to_owned(), id, Color32::WHITE)
}

/// What is seen of a text: the picture of each glyph, and where it is from the base line.
fn picture(fonts: &mut Fonts, text: &str, family: FontFamily) -> Vec<([f32; 2], ColorImage)> {
    let galley = lay_out(fonts, text, family);
    let atlas = fonts.image();
    let glyphs = galley.rows[0].row.glyphs.iter();
    let seen = glyphs.filter(|glyph| !glyph.uv_rect.is_nothing());
    seen.map(|glyph| {
        let [left, top] = glyph.uv_rect.min.map(usize::from);
        let [right, bottom] = glyph.uv_rect.max.map(usize::from);
        let corner = (glyph.pos + glyph.uv_rect.offset).round() - glyph.pos.to_vec2();
        let image = atlas.region_by_pixels(
            [left, top],
            [right.strict_sub(left), bottom.strict_sub(top)],
        );
        ([glyph.pos.x + corner.x, corner.y], image)
    })
    .collect()
}

fn proportional(fonts: &mut Fonts, text: &str) -> Vec<([f32; 2], ColorImage)> {
    picture(fonts, text, FontFamily::Proportional)
}

#[test]
fn a_letter_looks_the_same_however_it_is_written() {
    let mut fonts = fonts(installed([hack(), vietnamese()]));
    let mut seen = Vec::new();
    for letter in ["ế", "ệ", "ữ", "ẫ", "ợ", "ư", "ẹ"] {
        let apart: String = letter.nfd().collect();
        assert_ne!(apart, letter);
        // The one with marks first, so that no font has been found for the other one yet.
        let [drawn, whole] = [&apart, letter].map(|text| proportional(&mut fonts, text));
        assert_eq!(whole.len(), 1);
        assert!(drawn == whole, "{letter}");
        assert!(!seen.contains(&drawn), "{letter}");
        seen.push(drawn);
    }
}

#[test]
fn a_sentence_keeps_its_text_and_its_width() {
    let mut fonts = fonts(installed([hack(), vietnamese()]));
    let sentence = "những ợ ế ẫy";
    let apart: String = sentence.nfd().collect();
    let [whole, galley] =
        [sentence, &apart].map(|text| lay_out(&mut fonts, text, FontFamily::Proportional));
    assert!((whole.size().x - galley.size().x).abs() < 0.1);
    // There is a place for the text cursor before every character.
    assert_eq!(galley.text(), apart);
    assert_eq!(galley.rows[0].row.glyphs.len(), apart.chars().count());
}

/// The text goes to git, to a search and to other programs as it was written.
#[test]
fn what_is_copied_is_what_was_written() {
    let apart: String = "những ợ ế ẫy x\u{302}".nfd().collect();
    let context = Context::default();
    let provider = Arc::new(installed([vietnamese()]));
    let marks = mark_rasterizer(FontDefinitions::default(), Arc::clone(&provider));
    context.set_glyph_rasterizers(vec![marks]);
    context.set_font_providers(vec![provider]);
    let select_all = Event::Key {
        key: Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    let mut text = apart.clone();
    let mut copied = Vec::new();
    for events in [vec![], vec![select_all], vec![Event::Copy]] {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let output = context.run_ui(input, |ui| {
            ui.text_edit_singleline(&mut text).request_focus();
        });
        copied.extend(output.platform_output.commands.clone());
        output.drop_without_applying_deltas();
    }
    assert!(
        copied.contains(&OutputCommand::CopyText(apart.clone())),
        "{copied:?}",
    );
    assert_eq!(text, apart);
}

/// Every pixel that is not empty, and where it is.
fn pixels(pictures: &[([f32; 2], ColorImage)]) -> Vec<(Pos2, Color32)> {
    let mut pixels = Vec::new();
    for ([left, top], image) in pictures {
        let rows = image.pixels().chunks_exact(image.width());
        for (row, height) in rows.zip(0_u16..) {
            let columns = row.iter().zip(0_u16..);
            let places = columns.map(|(pixel, column)| {
                let corner = pos2(*left, *top);
                (corner + vec2(column.into(), height.into()), *pixel)
            });
            pixels.extend(places.filter(|(_, pixel)| pixel.a() > 0));
        }
    }
    pixels
        .sort_by(|(one, _), (other, _)| one.y.total_cmp(&other.y).then(one.x.total_cmp(&other.x)));
    pixels
}

/// The bundled font of the contents of files has the tone marks of Vietnamese.
#[test]
fn a_computer_without_fonts_shows_every_mark() {
    let mut mixed = fonts(installed([]));
    let mut in_hack = Fonts::new(TextOptions::default(), FontDefinitions::default());
    for letter in ["ế", "ệ", "ữ", "ẫ", "ợ", "x\u{301}"] {
        let apart: String = letter.nfd().collect();
        let drawn = pixels(&proportional(&mut mixed, &apart));
        // What egui draws where the font has every mark.
        let expected = pixels(&picture(&mut in_hack, &apart, FontFamily::Monospace));
        assert!(drawn == expected, "{letter}");
    }
}

/// Ubuntu is the better one for an interface, and it has the letter without its mark.
#[test]
fn a_font_with_the_whole_letter_is_found() {
    let fonts = installed([font_of_egui("Ubuntu-Light"), hack()]);
    let wanted = Wanted::new("x\u{301}", Spacing::Proportional).unwrap();
    let found = fonts.stand_in(wanted).unwrap();
    assert!(found.data.bytes() == hack());
}

/// A font may have a letter with two marks and not the one with the first of them alone.
#[test]
fn a_composed_character_needs_nothing_else() {
    let font = with_characters(&hack(), &BTreeMap::from([('ế', 200)]));
    let wanted = Wanted::new("ế", Spacing::Proportional).unwrap();
    assert!(installed([font]).stand_in(wanted).is_some());
}

/// Yoruba and the phonetic alphabet have letters that Unicode has no character for.
#[test]
fn a_mark_without_a_composed_letter_is_seen() {
    let mut fonts = fonts(installed([hack()]));
    for (letter, less) in [("x\u{323}\u{301}", "x\u{323}"), ("x\u{301}", "x")] {
        let [drawn, without] = [letter, less].map(|text| proportional(&mut fonts, text));
        assert!(drawn != without, "{letter}");
    }
}

#[test]
fn something_is_seen_of_a_mark_that_no_font_has() {
    let mut fonts = fonts(installed([]));
    for base in ["x", "ê", ""] {
        let drawn = proportional(&mut fonts, &format!("{base}{IN_NO_FONT}"));
        assert!(!drawn.is_empty(), "{base:?}");
        assert!(drawn != proportional(&mut fonts, base), "{base:?}");
    }
}

#[test]
fn hundreds_of_marks_stay_near_their_letter() {
    for mark in ['\u{301}', IN_NO_FONT] {
        let mut fonts = fonts(installed([hack()]));
        let marks: String = std::iter::repeat_n(mark, 200).collect();
        let start = Instant::now();
        let drawn = proportional(&mut fonts, &format!("x{marks}"));
        assert!(start.elapsed() < Duration::from_secs(2));
        let [(_, image)] = &drawn[..] else {
            panic!("{} pictures", drawn.len());
        };
        assert!(
            image.width() <= 84 && image.height() <= 84,
            "{:?}",
            image.resolution(),
        );
    }
}

/// Counts how often a font is searched for, and never finds one.
struct Counting(Arc<AtomicUsize>);

impl StandInSource for Counting {
    fn stand_in(&self, _: Wanted) -> Option<FontInsert> {
        self.0.fetch_add(1, Ordering::Relaxed);
        None
    }
}

fn counting() -> (GlyphRasterizer, Arc<AtomicUsize>) {
    let searches = Arc::new(AtomicUsize::new(0));
    let source = Counting(Arc::clone(&searches));
    (
        mark_rasterizer(FontDefinitions::default(), source),
        searches,
    )
}

/// Somebody can make up as many of the long ones as they like.
#[test]
fn no_font_is_searched_for_a_letter_of_no_language() {
    for (count, expected) in [(MOST_SEARCHED, 1), (MOST_SEARCHED + 1, 0)] {
        let (rasterizer, searches) = counting();
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::default());
        fonts.set_glyph_rasterizers(vec![rasterizer]);
        let marks = std::iter::repeat_n(IN_NO_FONT, count - 1);
        let letter: String = std::iter::once('x').chain(marks).collect();
        lay_out(&mut fonts, &letter, FontFamily::Proportional);
        assert_eq!(searches.load(Ordering::Relaxed), expected);
    }
}

#[test]
fn a_letter_that_its_font_has_is_left_to_egui() {
    let mut with = fonts(installed([hack()]));
    let mut without = Fonts::new(TextOptions::default(), FontDefinitions::default());
    for text in ["plain", "e\u{302}", "é", "1\u{fe0f}", "語"] {
        let text = format!("a{text}");
        let [with, without] =
            [&mut with, &mut without].map(|fonts| lay_out(fonts, &text, FontFamily::Monospace));
        let advances = |galley: &Galley| -> Vec<_> {
            let glyphs = galley.rows[0].row.glyphs.iter();
            glyphs
                .map(|glyph| (glyph.pos, glyph.advance_width))
                .collect()
        };
        assert_eq!(advances(&with), advances(&without), "{text:?}");
    }
}

#[test]
fn only_marks_that_can_be_seen_count() {
    for letter in ["e\u{301}", "\u{301}", "1\u{fe0f}\u{20e3}", "ม\u{e49}"] {
        assert!(has_mark(letter), "{letter:?}");
    }
    for letter in ["e", "é", "1\u{fe0f}", "👩\u{200d}💻", "葛\u{e0100}"] {
        assert!(!has_mark(letter), "{letter:?}");
    }
}

/// The shaper joins two characters at a time, so that it needs the one in between.
#[test]
fn a_mark_is_missing_unless_it_is_joined_or_in_the_font() {
    for (characters, letter, expected) in [
        ("eêế", "e\u{302}\u{301}", 0),
        ("eê\u{301}", "e\u{302}\u{301}", 0),
        ("e\u{302}\u{301}", "ế", 0),
        ("eê", "e\u{302}\u{301}", 1),
        ("e", "e\u{302}\u{301}", 2),
        ("eế", "e\u{302}\u{301}", 2),
        ("eê", "e\u{323}\u{302}", 1),
        ("e", "e\u{fe0f}", 0),
    ] {
        let missing = count_missing(letter, |character| characters.contains(character));
        assert_eq!(missing, expected, "{letter:?} with {characters}");
    }
}
