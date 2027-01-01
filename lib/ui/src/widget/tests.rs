use super::{boldness, elide_middle, header_toggle, shortened};
use crate::{icon::Icon, theme::Theme};
use egui::{Color32, Context, Event, FontId, Pos2, RawInput, Shape, epaint::ColorMode, pos2};

fn elided(text: &str, width: f32) -> String {
    let context = Context::default();
    let mut elided = String::new();
    let mut output = context.run_ui(RawInput::default(), |ui| {
        elided = elide_middle(ui.painter(), text, &FontId::monospace(10.0), width);
    });
    output.textures_delta.clear();
    elided
}

#[test]
fn a_long_text_keeps_both_of_its_ends() {
    let text = "/home/me/projects/ế/gitgrs";
    assert_eq!(elided(text, 1000.0), text);
    let short = elided(text, 80.0);
    let (head, tail) = short.split_once('…').unwrap();
    assert!(text.starts_with(head) && text.ends_with(tail), "{short}");
    assert!((3..20).contains(&head.len()), "{short}");
    assert_eq!(head.chars().count(), tail.chars().count(), "{short}");
    assert_eq!(elided(text, 0.0), "…");
}

#[test]
fn a_name_in_a_menu_keeps_its_ends() {
    assert_eq!(shortened("main"), "main");
    let name = format!("feature/{}-balloons", "é".repeat(60));
    let short = shortened(&name);
    assert_eq!(short.chars().count(), 49);
    assert!(short.starts_with("feature/é") && short.contains('…') && short.ends_with("é-balloons"));
}

/// The colours of the shapes that a button draws.
fn colours_of_toggle(theme: &Theme, pointer: Option<Pos2>) -> Vec<Color32> {
    let context = Context::default();
    let mut colours = Vec::new();
    for _ in 0..3 {
        let input = RawInput {
            events: pointer.map(Event::PointerMoved).into_iter().collect(),
            ..RawInput::default()
        };
        let mut output = context.run_ui(input, |ui| {
            header_toggle(ui, Icon::Minimize, "Find", "Ctrl+F", true, theme);
        });
        output.textures_delta.clear();
        let shapes = output.shapes.into_iter();
        colours = shapes.filter_map(|shape| colour_of(shape.shape)).collect();
    }
    colours
}

fn colour_of(shape: Shape) -> Option<Color32> {
    match shape {
        Shape::Rect(rect) => Some(rect.fill),
        Shape::LineSegment { stroke, .. } => Some(stroke.color),
        Shape::Path(path) => match path.stroke.color {
            ColorMode::Solid(colour) => Some(colour),
            ColorMode::UV(_) => None,
        },
        _ => None,
    }
}

#[test]
fn a_toggle_that_is_on_keeps_its_colours_under_the_pointer() {
    for theme in [Theme::dark(), Theme::light()] {
        for pointer in [None, Some(pos2(20.0, 20.0))] {
            let colours = colours_of_toggle(&theme, pointer);
            for expected in [theme.surface.accent, theme.ink.on_accent] {
                assert!(colours.contains(&expected), "{pointer:?}: {colours:?}");
            }
        }
    }
}

#[test]
fn a_bold_text_is_a_whole_number_of_pixels_wider() {
    for (pixels_per_point, expected) in [(0.5, 1.0), (1.0, 1.0), (1.5, 1.0), (2.0, 1.0), (3.0, 2.0)]
    {
        let pixels = boldness(pixels_per_point) * pixels_per_point;
        assert!(
            (pixels - expected).abs() < 1e-3,
            "{pixels} at {pixels_per_point}",
        );
    }
}
