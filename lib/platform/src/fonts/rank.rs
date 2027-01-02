//! Which of the fonts that have a character is the best one to stand in.

use egui::FontFamily;
use fontdb::{FaceInfo, Stretch, Style, Weight};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) enum Spacing {
    Proportional,
    Monospace,
}

impl Spacing {
    pub(super) fn of(family: &FontFamily) -> Self {
        match family {
            FontFamily::Monospace => Self::Monospace,
            _ => Self::Proportional,
        }
    }
}

/// The kinds of characters that different fonts are the best for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Script {
    Emoji,
    /// Chinese characters, whose shape depends on the country, and the scripts that are
    /// mixed with them.
    EastAsian,
    Other,
}

impl Script {
    pub(super) const ALL: [Self; 3] = [Self::Emoji, Self::EastAsian, Self::Other];

    pub(super) fn of(character: char) -> Self {
        match u32::from(character) {
            0x2600..=0x27bf | 0x2b00..=0x2bff | 0x1f000..=0x1faff => Self::Emoji,
            0x1100..=0x11ff
            | 0x2e80..=0x2fdf
            | 0x3000..=0x9fff
            | 0xac00..=0xd7ff
            | 0xf900..=0xfaff
            | 0xff00..=0xffef
            | 0x20000..=0x3ffff => Self::EastAsian,
            _ => Self::Other,
        }
    }
}

/// The country whose shapes of Chinese characters are the right ones.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum HanRegion {
    China,
    HongKong,
    #[default]
    Japan,
    Korea,
    Taiwan,
}

impl HanRegion {
    /// Read a locale such as `zh_TW.UTF-8`.
    pub(super) fn of_locale(locale: &str) -> Self {
        let name = locale.split(['.', '@']).next().unwrap_or_default();
        match name.split_once('_').unwrap_or((name, "")) {
            ("zh", "TW") => Self::Taiwan,
            ("zh", "HK" | "MO") => Self::HongKong,
            ("zh", _) => Self::China,
            ("ko", _) => Self::Korea,
            _ => Self::Japan,
        }
    }

    /// The words that font families name a region by.
    fn words(self) -> &'static [&'static str] {
        match self {
            Self::China => &["SC", "CN"],
            Self::HongKong => &["HK", "HC"],
            Self::Japan => &["JP"],
            Self::Korea => &["KR", "K"],
            Self::Taiwan => &["TC", "TW"],
        }
    }
}

/// The smallest rank is the best.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Rank {
    is_wrong_kind: bool,
    is_wrong_region: bool,
    is_wrong_spacing: bool,
    is_slanted: bool,
    weight_distance: u16,
    is_narrow_or_wide: bool,
    design: Design,
    /// Makes the choice the same every time.
    family: String,
}

/// Interfaces are set in sans-serif fonts, and the Noto fonts go with one another.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Design {
    NotoSans,
    Sans,
    Unknown,
    Serif,
}

impl Design {
    fn of(family: &str) -> Self {
        if family.starts_with("Noto Sans") {
            Self::NotoSans
        } else if family.contains("Sans") {
            Self::Sans
        } else if family.contains("Serif") {
            Self::Serif
        } else {
            Self::Unknown
        }
    }
}

pub(super) fn rank(face: &FaceInfo, script: Script, spacing: Spacing, region: HanRegion) -> Rank {
    let family = face
        .families
        .first()
        .map(|(name, _)| name.clone())
        .unwrap_or_default();
    let is_emoji_font = family.to_lowercase().contains("emoji");
    let is_of_region = family.split(' ').any(|word| region.words().contains(&word));
    Rank {
        is_wrong_kind: is_emoji_font != (script == Script::Emoji),
        is_wrong_region: script == Script::EastAsian && !is_of_region,
        is_wrong_spacing: face.monospaced != (spacing == Spacing::Monospace),
        is_slanted: face.style != Style::Normal,
        weight_distance: face.weight.0.abs_diff(Weight::NORMAL.0),
        is_narrow_or_wide: face.stretch != Stretch::Normal,
        design: Design::of(&family),
        family,
    }
}
