use super::{HanRegion, Script, Spacing, rank};
use fontdb::{FaceInfo, ID, Language, Source, Stretch, Style, Weight};
use pretty_assertions::assert_eq;
use std::sync::Arc;

fn face(family: &str) -> FaceInfo {
    FaceInfo {
        id: ID::dummy(),
        source: Source::Binary(Arc::new([])),
        index: 0,
        families: vec![(family.to_owned(), Language::English_UnitedStates)],
        post_script_name: String::new(),
        style: Style::Normal,
        weight: Weight::NORMAL,
        stretch: Stretch::Normal,
        monospaced: family.contains("Mono"),
    }
}

/// The families in the order in which they are tried.
fn order(faces: &[FaceInfo], character: char, spacing: Spacing) -> Vec<&str> {
    let mut faces: Vec<_> = faces.iter().collect();
    let script = Script::of(character);
    faces.sort_by_cached_key(|face| rank(face, script, spacing, HanRegion::Korea));
    faces
        .iter()
        .map(|face| face.families[0].0.as_str())
        .collect()
}

fn order_of(families: &[&str], character: char) -> Vec<String> {
    let faces: Vec<_> = families.iter().copied().map(face).collect();
    order(&faces, character, Spacing::Proportional)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[test]
fn sans_serif_fonts_go_with_an_interface() {
    let families = ["FreeSerif", "Loma", "FreeSans", "Noto Sans Thai"];
    let expected = ["Noto Sans Thai", "FreeSans", "Loma", "FreeSerif"];
    assert_eq!(order_of(&families, 'ก'), expected);
}

#[test]
fn emoji_come_from_emoji_fonts_and_nothing_else_does() {
    let families = ["Noto Color Emoji", "Noto Sans Symbols"];
    assert_eq!(order_of(&families, '🦀')[0], "Noto Color Emoji");
    assert_eq!(order_of(&families, '→')[0], "Noto Sans Symbols");
}

#[test]
fn chinese_characters_have_the_shapes_of_the_region() {
    let families = ["Noto Sans CJK JP", "Noto Sans CJK KR", "Noto Sans CJK SC"];
    for character in ['直', '한', 'か'] {
        assert_eq!(
            order_of(&families, character)[0],
            "Noto Sans CJK KR",
            "{character}",
        );
    }
}

#[test]
fn a_font_goes_with_the_spacing_of_the_text() {
    let faces = [face("Noto Sans"), face("Noto Sans Mono")];
    assert_eq!(order(&faces, 'ế', Spacing::Monospace)[0], "Noto Sans Mono");
    assert_eq!(order(&faces, 'ế', Spacing::Proportional)[0], "Noto Sans");
}

#[test]
fn upright_faces_of_regular_weight_and_width_come_first() {
    let faces = [
        FaceInfo {
            style: Style::Italic,
            ..face("Italic")
        },
        FaceInfo {
            weight: Weight::BOLD,
            ..face("Bold")
        },
        FaceInfo {
            weight: Weight::MEDIUM,
            ..face("Medium")
        },
        FaceInfo {
            stretch: Stretch::Condensed,
            ..face("Condensed")
        },
        face("Regular"),
    ];
    let expected = ["Regular", "Condensed", "Medium", "Bold", "Italic"];
    assert_eq!(order(&faces, 'ế', Spacing::Proportional), expected);
}

#[test]
fn the_region_follows_the_locale() {
    let region = HanRegion::of_locale;
    assert_eq!(region("zh_CN.UTF-8"), HanRegion::China);
    assert_eq!(region("zh_TW"), HanRegion::Taiwan);
    assert_eq!(region("zh_HK@stroke"), HanRegion::HongKong);
    assert_eq!(region("ko"), HanRegion::Korea);
    assert_eq!(region("ja_JP.UTF-8"), HanRegion::Japan);
    assert_eq!(region("vi_VN.UTF-8"), HanRegion::Japan);
}
