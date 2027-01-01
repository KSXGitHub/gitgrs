//! Reads font files, which are untrusted.

use super::FontWeight;
use crate::panics::caught;
use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId,
    epaint::{
        TextOptions,
        text::{FontTweak, Fonts, VariationCoords},
    },
};
use fontdb::{Database, FaceInfo, ID, Source};
use skrifa::{FontRef, MetadataProvider, Tag};
use std::{collections::BTreeSet, fs, io, sync::Arc};

/// What a font has to draw before it is trusted with the text of a window.
const TRIAL_TEXT: &str = "Agjm 0189";

const WEIGHT_AXIS: Tag = Tag::new(b"wght");

/// Find out which of the characters a face has.
pub(super) fn characters_covered(
    database: &Database,
    face: ID,
    characters: &BTreeSet<char>,
) -> BTreeSet<char> {
    let covered = |bytes: &[u8], index: u32| {
        let Ok(font) = FontRef::from_index(bytes, index) else {
            return BTreeSet::new();
        };
        let charmap = font.charmap();
        let is_covered = |character: &char| charmap.map(*character).is_some();
        characters.iter().copied().filter(is_covered).collect()
    };
    caught(|| database.with_face_data(face, covered))
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub(super) fn covers(font: &FontData, character: char) -> bool {
    FontRef::from_index(font.bytes(), font.index)
        .is_ok_and(|font| font.charmap().map(character).is_some())
}

/// Load a face into memory, where no change of the file reaches it. `None` if it cannot
/// draw the sample.
pub(super) fn read_face(
    face: &FaceInfo,
    weight: FontWeight,
    sample: char,
) -> io::Result<Option<FontData>> {
    let bytes = match &face.source {
        Source::Binary(bytes) => Arc::clone(bytes),
        Source::File(path) | Source::SharedFile(path, _) => Arc::new(fs::read(path)?),
    };
    let font = FontData::from_blob(bytes, face.index);
    let font = caught(|| at_weight(font, weight)).ok();
    Ok(font.filter(|font| can_draw(font, sample)))
}

/// Set a font whose weight is variable to a weight.
fn at_weight(font: FontData, weight: FontWeight) -> FontData {
    let axis = FontRef::from_index(font.bytes(), font.index)
        .ok()
        .and_then(|font| font.axes().get_by_tag(WEIGHT_AXIS));
    let Some(axis) = axis else {
        return font;
    };
    let weight = f32::from(weight.0)
        .max(axis.min_value())
        .min(axis.max_value());
    font.tweak(FontTweak {
        coords: VariationCoords::new([(b"wght", weight)]),
        ..FontTweak::default()
    })
}

/// Lay a text out the way that a window will, where a panic does no harm.
fn can_draw(font: &FontData, sample: char) -> bool {
    if !covers(font, sample) {
        return false;
    }
    let drawn = caught(|| {
        let family = FontFamily::Proportional;
        let name = "trial".to_owned();
        let definitions = FontDefinitions {
            font_data: [(name.clone(), Arc::new(font.clone()))].into(),
            families: [(family.clone(), vec![name])].into(),
        };
        let mut fonts = Fonts::new(TextOptions::default(), definitions);
        let text = format!("{TRIAL_TEXT} {sample}");
        let galley = fonts.with_pixels_per_point(1.0).layout_no_wrap(
            text,
            FontId::new(14.0, family),
            Color32::WHITE,
        );
        galley.size().is_finite()
    });
    drawn == Ok(true)
}
