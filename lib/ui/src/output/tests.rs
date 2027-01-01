use super::{OutputDialog, Paint, spans};
use crate::{WindowCommand, env::Effect, testing::Stage};
use egui::{Color32, Key, Modifiers};
use pretty_assertions::assert_eq;
use std::time::{Duration, Instant};

const RED: Color32 = Color32::from_rgb(200, 0, 0);
const BLUE: Color32 = Color32::from_rgb(0, 0, 200);

#[test]
fn links_are_on_top_of_other_colours() {
    let paint = |range, colour| Paint { range, colour };
    let runs = [paint(0..4, Color32::WHITE), paint(4..10, RED)];
    let spans = spans(&runs, &[paint(6..14, BLUE)], Color32::WHITE);
    let spans = spans.iter().map(|span| (span.length, span.colour.0));
    let spans: Vec<_> = spans.collect();
    assert_eq!(
        spans,
        [
            (4, [255; 3]),
            (2, [200, 0, 0]),
            (4, [0, 0, 200]),
            (4, [0, 0, 200])
        ],
    );
}

fn shown(output: &str) -> Stage {
    let mut stage = Stage::with_home();
    let dialog = OutputDialog::new("Output".to_owned(), "Results:".to_owned(), output);
    stage.act(move |env| env.emit(Effect::Show(Box::new(dialog))));
    stage.wait_for("Results:");
    stage
}

#[test]
fn the_output_is_copied_without_its_colours() {
    let mut stage = shown("one \u{1b}[31mred\u{1b}[0m\ntwo \u{1b}[1;38;5;21mblue\u{1b}[0m\n");
    stage.wait_for("red");
    stage.settled_picture("output");
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::C);
    assert_eq!(stage.copied.as_deref(), Some("one red\ntwo blue\n"));
    stage.copied = None;
    stage.click("Copy");
    assert_eq!(stage.copied.as_deref(), Some("one red\ntwo blue\n"));
    stage.click("Close");
    assert!(!stage.shows("Results:"));
}

#[test]
fn a_link_in_the_output_opens() {
    let mut stage = shown("See https://example.com/new/1 for more\n");
    stage.wait_for("https://example.com/new/1");
    stage.click("See https://example.com/new/1 for more");
    let expected = WindowCommand::OpenUri("https://example.com/new/1".to_owned());
    assert_eq!(stage.commands, [expected]);
    stage.settled_picture("output-link");
}

/// A server may send such a line.
#[test]
fn a_line_with_many_colours_does_not_hold_up_the_window() {
    let mut stage = shown(&"\u{1b}[31;4ma\u{1b}[32mb".repeat(50_000));
    let start = Instant::now();
    stage.frame();
    let time = start.elapsed();
    assert!(time < Duration::from_secs(3), "{time:?}");
}
