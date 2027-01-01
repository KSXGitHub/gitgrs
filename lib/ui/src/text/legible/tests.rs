use super::legible;
use crate::theme::Theme;
use egui::Color32;
use pretty_assertions::assert_eq;

#[test]
fn a_colour_that_can_be_read_stays() {
    for (ink, behind) in [
        (Color32::WHITE, Color32::BLACK),
        (Color32::BLACK, Color32::WHITE),
        (Color32::from_rgb(198, 120, 221), Color32::from_gray(17)),
    ] {
        assert_eq!(legible(ink, behind), ink);
    }
}

#[test]
fn a_colour_that_cannot_be_read_gets_lighter_or_darker() {
    let comment = Color32::from_rgb(92, 99, 112);
    for (theme, is_lighter) in [(Theme::dark(), true), (Theme::light(), false)] {
        let colours = &theme.diff;
        for behind in [colours.added_part, colours.removed_part] {
            let ink = legible(behind, behind);
            assert_eq!(ink.r() > behind.r(), is_lighter, "{ink:?} on {behind:?}");
        }
    }
    // Blue is darker than it seems.
    let blue = Color32::from_rgb(89, 0, 255);
    assert_ne!(legible(blue, Color32::BLACK), blue);
    let ink = legible(comment, Theme::dark().diff.removed);
    assert!(ink.g() > comment.g() && ink != Color32::WHITE, "{ink:?}");
}
