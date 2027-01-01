//! Text that can be read on any background.

use egui::{Color32, Rgba};

/// The contrast ratio, as the Web Content Accessibility Guidelines define it, that text has
/// at least. Most colours of most schemes have it, and stay as they are.
const LEAST_CONTRAST: f32 = 3.5;
/// How light a background is that black and white can be read on equally well.
const MIDDLE: f32 = 0.179;
const STEPS: u8 = 8;

/// How light a colour is, by the same guidelines.
fn luminance(colour: Color32) -> f32 {
    let colour = Rgba::from(colour);
    0.2126 * colour.r() + 0.7152 * colour.g() + 0.0722 * colour.b()
}

/// The colour, or one between it and black or white that can be read on what is behind it.
///
/// The colours of a syntax are made for the background of their scheme, and the ones of a
/// program for that of a terminal. Neither knows about the lines of a diff.
pub(super) fn legible(ink: Color32, behind: Color32) -> Color32 {
    let behind = luminance(behind);
    let goal = if behind < MIDDLE {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let mixed = |step: u8| ink.lerp_to_gamma(goal, f32::from(step) / f32::from(STEPS));
    let is_legible = |ink: &Color32| {
        let ink = luminance(*ink);
        (ink.max(behind) + 0.05) / (ink.min(behind) + 0.05) >= LEAST_CONTRAST
    };
    (0..STEPS).map(mixed).find(is_legible).unwrap_or(goal)
}

#[cfg(test)]
mod tests;
