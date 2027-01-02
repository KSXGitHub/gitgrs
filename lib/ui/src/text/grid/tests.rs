use super::{Colouring, Grid, Kind, ordered_runs, runs};
use crate::{
    bidi::Base,
    text::{cells::Column, order::Order},
};
use egui::{Color32, FontId, vec2};
use gitgrs_highlight::{Colour, Span};
use gitgrs_settings::TabWidth;
use pretty_assertions::assert_eq;

fn outline(text: &str) -> Vec<(&str, usize, Kind)> {
    let runs = runs(text, TabWidth::new(4), Column(0)..Column(100)).into_iter();
    runs.map(|run| (text.get(run.bytes).unwrap(), run.column.0, run.kind))
        .collect()
}

#[test]
fn letters_are_drawn_together_and_the_rest_apart() {
    let expected = [
        ("fn a", 4, Kind::Letters),
        ("漢", 8, Kind::Wide),
        ("字", 10, Kind::Wide),
        ("é ы ", 12, Kind::Letters),
    ];
    assert_eq!(outline("\tfn a漢字é ы "), expected);
}

#[test]
fn what_would_hide_something_is_shown() {
    let expected = [
        ("a", 0, Kind::Letters),
        ("\u{202e}", 1, Kind::Control),
        ("b", 3, Kind::Letters),
        ("\u{1b}", 4, Kind::Control),
        ("\u{200b}", 5, Kind::Control),
        ("\u{feff}", 7, Kind::Control),
        ("c", 9, Kind::Letters),
    ];
    assert_eq!(outline("a\u{202e}b\u{1b}\u{200b}\u{feff}c"), expected);
}

/// A tab is as wide as the columns say, and not as the font says.
#[test]
fn what_comes_after_a_tab_is_drawn_in_its_column() {
    let expected = [("a", 0, Kind::Letters), ("b", 4, Kind::Letters)];
    assert_eq!(outline("a\tb"), expected);
}

#[test]
fn a_word_that_is_read_from_right_to_left_is_drawn_as_a_whole() {
    let text = "a (שלום \u{202e}עב) b";
    let order = Order::new(text, 0..text.len(), TabWidth::new(4), Base::Left);
    let order = order.expect("it is another one");
    let runs = ordered_runs(text, &order, &(Column(0)..Column(100))).into_iter();
    let runs = runs.map(|run| {
        let part = text.get(run.bytes).unwrap();
        (part, run.column.0, run.kind, run.rtl_width)
    });
    let expected = [
        ("a (", 0, Kind::Letters, None),
        ("עב", 3, Kind::Letters, Some(2)),
        ("\u{202e}", 5, Kind::Control, Some(2)),
        ("שלום", 8, Kind::Letters, Some(4)),
        (") b", 12, Kind::Letters, None),
    ];
    assert_eq!(runs.collect::<Vec<_>>(), expected);
}

#[test]
fn a_part_of_a_line_keeps_its_colours() {
    let grid = Grid {
        font: FontId::monospace(10.0),
        cell: vec2(6.0, 14.0),
        tab: TabWidth::new(4),
    };
    let span = |length, red| Span {
        length,
        colour: Colour([red, 0, 0]),
        is_bold: false,
        is_italic: false,
    };
    let spans = [span(3, 1), span(4, 2), span(2, 3)];
    let colouring = Colouring {
        spans: &spans,
        ink: Color32::BLACK,
        behind: Color32::WHITE,
    };
    let job = grid.coloured("234567890", 2..11, colouring);
    let sections = job.sections.iter().map(|section| {
        let range = section.byte_range.start.0..section.byte_range.end.0;
        (job.text.get(range).unwrap(), section.format.color.r())
    });
    let sections: Vec<_> = sections.collect();
    assert_eq!(sections, [("2", 1), ("3456", 2), ("78", 3), ("90", 0)]);
}
