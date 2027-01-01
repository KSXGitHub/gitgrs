use super::{elide_middle, shortened};
use egui::{Context, FontId, RawInput};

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
