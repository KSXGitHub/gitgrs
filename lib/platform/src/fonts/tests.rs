use super::{FontError, FontWeight, InstalledFonts};
use egui::{
    Context, FontData, FontDefinitions, FontFamily, FontId, RawInput,
    epaint::text::{FallbackRequest, FontInsert, FontProvider},
};
use pretty_assertions::assert_eq;
use std::{fs, sync::Arc};
use tempfile::{TempDir, tempdir};

/// A character that Hack has and Ubuntu lacks.
pub(super) const ONLY_IN_HACK: char = '∀';

/// A character that neither has.
pub(super) const IN_NEITHER: char = '語';

/// The bytes of a font that comes with egui: `Hack` or `Ubuntu-Light`.
pub(super) fn font_of_egui(name: &str) -> Vec<u8> {
    FontDefinitions::default().font_data[name].bytes().to_vec()
}

fn directory(files: &[(&str, &[u8])]) -> (TempDir, InstalledFonts) {
    let directory = tempdir().unwrap();
    for (name, bytes) in files {
        fs::write(directory.path().join(name), bytes).unwrap();
    }
    let fonts = InstalledFonts::in_directory(directory.path());
    (directory, fonts)
}

pub(super) fn ask(provider: &dyn FontProvider, character: char) -> Option<FontInsert> {
    provider.font_for(&FallbackRequest {
        cluster: &character.to_string(),
        family: &FontFamily::Monospace,
    })
}

/// Fill a table of a font with a byte.
fn break_table(mut font: Vec<u8>, tag: &[u8; 4], filler: u8) -> Vec<u8> {
    // An entry of the directory holds the tag, a checksum, the offset and the length.
    let entry = font
        .array_windows::<16>()
        .find(|entry| entry.starts_with(tag))
        .unwrap();
    let (words, _) = entry.as_chunks();
    let [offset, length] = [2, 3].map(|word: usize| u32::from_be_bytes(words[word]) as usize);
    font.iter_mut()
        .skip(offset)
        .take(length)
        .for_each(|byte| *byte = filler);
    font
}

#[test]
fn monospace_families_are_listed_by_name() {
    let (_directory, fonts) = directory(&[
        ("one.ttf", &font_of_egui("Hack")),
        ("two.ttf", &font_of_egui("Ubuntu-Light")),
        ("three.ttf", b"no font"),
    ]);
    assert_eq!(fonts.monospace_families(), ["Hack"]);
}

#[test]
fn a_chosen_family_is_loaded() {
    let hack = font_of_egui("Hack");
    let (_directory, fonts) = directory(&[("hack.ttf", &hack)]);
    let font = fonts.load("Hack", FontWeight::BOLD).unwrap();
    assert!(font.bytes() == hack);
}

#[test]
fn a_family_that_cannot_be_used_is_an_error() {
    let damaged = break_table(font_of_egui("Hack"), b"cmap", 0xff);
    let (directory, fonts) = directory(&[
        ("hack.ttf", &damaged),
        ("ubuntu.ttf", &font_of_egui("Ubuntu-Light")),
    ]);
    fs::remove_file(directory.path().join("ubuntu.ttf")).unwrap();
    let load = |family| fonts.load(family, FontWeight::REGULAR);
    assert!(matches!(load("Hack"), Err(FontError::Damaged { .. })));
    assert!(matches!(
        load("Absent"),
        Err(FontError::NotInstalled { .. })
    ));
    assert!(matches!(load("Ubuntu"), Err(FontError::Unreadable { .. })));
}

#[test]
fn a_font_stands_in_where_it_has_the_character() {
    let (_directory, fonts) = directory(&[("hack.ttf", &font_of_egui("Hack"))]);
    assert!(ask(&fonts, IN_NEITHER).is_none());
    assert!(ask(&fonts, ONLY_IN_HACK).is_some());
}

/// The fonts are read once, so a second look does not go to the files.
#[test]
fn the_outcome_of_a_search_is_kept() {
    let (directory, fonts) = directory(&[("hack.ttf", &font_of_egui("Hack"))]);
    let first = ask(&fonts, ONLY_IN_HACK).unwrap();
    ask(&fonts, IN_NEITHER);
    drop(directory);
    assert_eq!(ask(&fonts, ONLY_IN_HACK).unwrap().name, first.name);
    assert_eq!(ask(&fonts, 'a').unwrap().name, first.name);
    assert!(ask(&fonts, IN_NEITHER).is_none());
}

#[test]
fn a_damaged_font_is_passed_over() {
    let damaged = break_table(font_of_egui("Hack"), b"cmap", 0);
    let (_directory, fonts) = directory(&[
        ("damaged.ttf", &damaged),
        ("hack.ttf", &font_of_egui("Hack")),
    ]);
    let found = ask(&fonts, ONLY_IN_HACK).unwrap();
    assert!(!found.name.starts_with("bundled"), "{}", found.name);
}

/// The font of the interface has no arrow, for instance.
#[test]
fn a_font_that_comes_with_the_program_stands_in_where_none_is_installed() {
    let (_directory, fonts) = directory(&[]);
    for character in ['→', ONLY_IN_HACK] {
        assert!(ask(&fonts, character).is_some(), "{character}");
    }
    assert!(ask(&fonts, IN_NEITHER).is_none());
}

#[test]
fn no_damage_to_a_font_gets_through() {
    for table in [
        b"glyf", b"loca", b"cmap", b"hmtx", b"maxp", b"head", b"hhea", b"fpgm", b"GSUB",
    ] {
        for filler in [0, 0x7f, 0xff] {
            let damaged = break_table(font_of_egui("Hack"), table, filler);
            let (_directory, fonts) = directory(&[("damaged.ttf", &damaged)]);
            let chosen = fonts.load("Hack", FontWeight::REGULAR).ok();
            let found = ask(&fonts, ONLY_IN_HACK).map(|font| font.data);
            for font in [chosen, found].into_iter().flatten() {
                draw(font);
            }
        }
    }
}

/// Draw a text with a font alone. What it looks like does not matter.
fn draw(font: FontData) {
    let context = Context::default();
    let name = "font".to_owned();
    context.set_fonts(FontDefinitions {
        font_data: [(name.clone(), Arc::new(font))].into(),
        families: [
            (FontFamily::Proportional, vec![name.clone()]),
            (FontFamily::Monospace, vec![name]),
        ]
        .into(),
    });
    context
        .run_ui(RawInput::default(), |ui| {
            ui.monospace("The quick brown fox jumps over the lazy dog, 0123456789.");
        })
        .drop_without_applying_deltas();
}

/// Without a search of its own, egui draws a box.
#[test]
fn egui_draws_a_character_that_its_own_fonts_lack() {
    let (_directory, fonts) = directory(&[("hack.ttf", &font_of_egui("Hack"))]);
    let context = Context::default();
    let mut definitions = FontDefinitions::default();
    definitions
        .families
        .insert(FontFamily::Proportional, vec!["Ubuntu-Light".to_owned()]);
    context.set_fonts(definitions);
    let has_character = || {
        let mut has_character = false;
        let output = context.run_ui(RawInput::default(), |ui| {
            has_character =
                ui.fonts_mut(|fonts| fonts.has_glyph(&FontId::proportional(14.0), ONLY_IN_HACK));
        });
        output.drop_without_applying_deltas();
        has_character
    };
    assert!(!has_character());
    context.set_font_providers(vec![Arc::new(fonts)]);
    assert!(has_character());
}
