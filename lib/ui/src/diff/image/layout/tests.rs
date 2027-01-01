use super::{CAPTION, CONTROLS, Extents, GAP, MARGIN, SLIDER, Side};
use crate::diff::image::{Mode, Pane};
use egui::vec2;
use pretty_assertions::assert_eq;

fn pane(width: f32) -> Pane {
    Pane {
        width,
        pixels_per_point: 1.0,
    }
}

fn pictures(old: (u32, u32), new: (u32, u32)) -> Extents {
    Extents {
        old: Some(Side::Picture(old.0, old.1)),
        new: Some(Side::Picture(new.0, new.1)),
    }
}

#[test]
fn pictures_that_fit_are_not_enlarged() {
    let (old, new) = pictures((300, 20), (200, 40)).side_by_side(pane(1000.0));
    assert_eq!(old, Some(vec2(300.0, 20.0)));
    assert_eq!(new, Some(vec2(200.0, 40.0)));
}

#[test]
fn the_width_is_divided_in_proportion() {
    let width = 600.0 + GAP + 2.0 * MARGIN;
    let (old, new) = pictures((800, 400), (400, 400)).side_by_side(pane(width));
    assert_eq!(old, Some(vec2(400.0, 200.0)));
    assert_eq!(new, Some(vec2(200.0, 200.0)));
}

#[test]
fn a_small_picture_leaves_room_for_its_caption() {
    let width = 600.0 + GAP + 2.0 * MARGIN;
    let (old, new) = pictures((10, 10), (990, 99)).side_by_side(pane(width));
    let right = new.expect("there is one").x;
    assert!(right <= 450.0 && right > 400.0, "{right}");
    assert!(old.expect("there is one").x <= 10.0);
}

/// It is only small because the other one is so wide.
#[test]
fn a_picture_made_small_leaves_room_for_its_caption_too() {
    let width = 600.0 + GAP + 2.0 * MARGIN;
    let (old, new) = pictures((200, 100), (1800, 100)).side_by_side(pane(width));
    assert_eq!(new.expect("there is one").x, 450.0);
    assert_eq!(old.expect("there is one").x, 50.0);
}

#[test]
fn a_picture_alone_has_all_of_the_width() {
    let alone = Extents {
        old: None,
        new: Some(Side::Picture(900, 90)),
    };
    let (_, new) = alone.side_by_side(pane(600.0 + 2.0 * MARGIN));
    assert_eq!(new, Some(vec2(600.0, 60.0)));
}

#[test]
fn a_fine_screen_shows_each_pixel_once() {
    let fine = Pane {
        pixels_per_point: 2.0,
        ..pane(1000.0)
    };
    let (old, _) = pictures((300, 20), (200, 40)).side_by_side(fine);
    assert_eq!(old, Some(vec2(150.0, 10.0)));
}

#[test]
fn a_composite_has_the_larger_width_and_the_larger_height() {
    let extents = pictures((100, 400), (200, 50));
    let composite = extents.composite(pane(1000.0));
    assert_eq!(composite.whole, vec2(200.0, 400.0));
    assert_eq!(composite.old, vec2(100.0, 400.0));
    let composite = extents.composite(pane(100.0 + 2.0 * MARGIN));
    assert_eq!(composite.whole, vec2(100.0, 200.0));
    assert_eq!(composite.old, vec2(50.0, 200.0));
    assert_eq!(composite.new, vec2(100.0, 25.0));
}

#[test]
fn the_height_follows_the_mode_and_the_width() {
    let extents = pictures((100, 100), (100, 300));
    let height = |mode, width| extents.height(mode, pane(width));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a cast of a float saturates"
    )]
    let sum = |parts: &[f32]| parts.iter().sum::<f32>().ceil() as u64;
    let fixed = CONTROLS + MARGIN;
    let wide = height(Mode::SideBySide, 1000.0);
    assert_eq!(wide, sum(&[fixed, CAPTION, 300.0]));
    assert_eq!(height(Mode::Difference, 1000.0), sum(&[fixed, 300.0]));
    assert_eq!(height(Mode::Slider, 1000.0), sum(&[fixed, SLIDER, 300.0]));
    let narrow = height(Mode::Difference, 50.0 + 2.0 * MARGIN);
    assert_eq!(narrow, sum(&[fixed, 150.0]));
}

#[test]
fn two_pictures_are_needed_to_compare_them() {
    let picture = Some(Side::Picture(1, 1));
    for (old, new, expected) in [
        (picture, picture, true),
        (None, picture, false),
        (picture, None, false),
        (picture, Some(Side::Failure), false),
    ] {
        assert_eq!(Extents { old, new }.can_compare(), expected);
    }
}
