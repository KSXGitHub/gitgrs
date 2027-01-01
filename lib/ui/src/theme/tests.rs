use super::Theme;
use egui::{Color32, Rgba};

/// The contrast ratio of the Web Content Accessibility Guidelines.
fn contrast(one: Color32, other: Color32) -> f32 {
    let [dark, light] = {
        let mut both = [one, other].map(|colour| Rgba::from(colour).intensity());
        both.sort_by(f32::total_cmp);
        both
    };
    (light + 0.05) / (dark + 0.05)
}

#[test]
fn the_frame_of_a_field_and_a_chosen_text_can_be_seen() {
    for theme in [Theme::dark(), Theme::light()] {
        let selection = theme.visuals().selection;
        let surface = &theme.surface;
        for behind in [selection.bg_fill, surface.content, surface.raised] {
            let contrast = contrast(selection.stroke.color, behind);
            assert!(contrast > 4.5, "{contrast} on {behind:?}");
        }
    }
}

#[test]
fn a_box_that_is_not_ticked_can_be_seen() {
    for theme in [Theme::dark(), Theme::light()] {
        let widgets = theme.visuals().widgets;
        let surface = &theme.surface;
        for behind in [surface.pane, surface.content, surface.raised] {
            for state in [&widgets.inactive, &widgets.hovered] {
                let contrast = contrast(state.bg_stroke.color, behind);
                assert!(contrast >= 3.0, "{contrast} on {behind:?}");
            }
        }
    }
}
