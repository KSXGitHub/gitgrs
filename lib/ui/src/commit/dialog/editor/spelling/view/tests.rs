use super::{Passage, VisibleRows, Word};
use egui::{Color32, Context, FontId, RawInput, Rect, pos2};
use pretty_assertions::assert_eq;

fn words(message: &str, visible: std::ops::Range<usize>) -> Vec<Word> {
    let mut passage = Passage::default();
    passage.update(message, visible);
    passage.words
}

#[test]
fn a_word_is_found_in_bytes_and_in_characters() {
    let message = "äöü one\nßß two\n";
    let expected = [
        Word {
            bytes: 11..15,
            characters: 8..10,
        },
        Word {
            bytes: 16..19,
            characters: 11..14,
        },
    ];
    assert_eq!(words(message, 9..10), expected);
}

#[test]
fn the_words_follow_the_message_and_the_view() {
    let mut passage = Passage::default();
    passage.update("one\ntwo", 0..1);
    assert_eq!(passage.words.len(), 1);
    passage.update("one\ntwo", 0..6);
    assert_eq!(passage.words.len(), 2);
    passage.update("onetwo\n", 0..6);
    assert_eq!(passage.words.len(), 1);
}

#[test]
fn only_the_rows_within_the_view_are_visible() {
    let context = Context::default();
    let mut visible = Vec::new();
    let mut output = context.run_ui(RawInput::default(), |ui| {
        let text = "äb\n".repeat(100);
        let font = FontId::monospace(10.0);
        let galley = ui.painter().layout_no_wrap(text, font, Color32::WHITE);
        let height = galley.rows[1].pos.y;
        let origin = pos2(5.0, 50.0);
        for (from, to) in [(10.5, 12.5), (-3.0, 0.5), (99.5, 200.0), (200.0, 300.0)] {
            let range = (50.0 + from * height)..=(50.0 + to * height);
            let clip = Rect::from_x_y_ranges(0.0..=100.0, range);
            visible.push(VisibleRows::find(&galley, origin, clip).characters);
        }
    });
    output.textures_delta.clear();
    visible.dedup();
    // Each row has two characters, and the end of the line.
    assert_eq!(visible, [30..38, 0..2, 297..300, 0..0]);
}
