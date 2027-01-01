use crate::env::Env;
use egui::{Align2, Color32, FontId, Sense, Ui, Vec2};
use gitgrs_git::Identity;
use std::hash::{DefaultHasher, Hash, Hasher};

const COLOURS: [Color32; 8] = [
    Color32::from_rgb(0x1c, 0x71, 0xd8),
    Color32::from_rgb(0x2e, 0x8b, 0x57),
    Color32::from_rgb(0xa5, 0x1d, 0x2d),
    Color32::from_rgb(0x81, 0x3d, 0x9c),
    Color32::from_rgb(0x86, 0x5e, 0x3c),
    Color32::from_rgb(0xc6, 0x46, 0x00),
    Color32::from_rgb(0x1f, 0x7a, 0x8c),
    Color32::from_rgb(0x5e, 0x5c, 0x64),
];

/// Up to two letters that a name begins with.
fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let words = [words.next(), words.next_back()].into_iter().flatten();
    let mut letters = words.map(str::chars);
    let letters = letters
        .by_ref()
        .filter_map(|mut letters| letters.find(|letter| letter.is_alphanumeric()));
    letters.flat_map(char::to_uppercase).collect()
}

/// Draw a picture that stands for a person.
pub(crate) fn show(ui: &mut Ui, person: &Identity, size: f32, _env: &Env<'_>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let mut hasher = DefaultHasher::new();
    person.email.hash(&mut hasher);
    let index = hasher.finish().checked_rem(COLOURS.len() as u64);
    let index = index.map(usize::try_from).and_then(Result::ok);
    let colour = index.and_then(|index| COLOURS.get(index)).copied();
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, colour.unwrap_or(Color32::GRAY));
    let font = FontId::proportional(size * 0.4);
    let initials = initials(&person.name.to_string());
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        initials,
        font,
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests;
