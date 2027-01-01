use super::{PixelRect, PixelSize, Subpixel, first_centre_from, row_range};
use pretty_assertions::assert_eq;

fn at(pixels: f32) -> Subpixel {
    Subpixel::from_pixels(pixels).unwrap()
}

#[test]
fn a_pixel_belongs_to_the_side_that_its_centre_is_on() {
    for (position, first) in [
        (-1e30, 0),
        (-0.5, 0),
        (0.5, 0),
        (0.504, 1),
        (1.0, 1),
        (1.5, 1),
        (7.75, 8),
        (1e30, u16::MAX),
    ] {
        assert_eq!(at(position).first_centre(), first, "{position}");
        assert_eq!(first_centre_from(f64::from(position)), first, "{position}");
    }
}

#[test]
fn a_position_is_rounded_to_a_step() {
    assert_eq!(at(3.000_9), at(3.0));
    assert_eq!(at(-3.000_9), at(-3.0));
    assert_ne!(at(3.003), at(3.0));
    assert_eq!(at(-2.25).to_pixels(), -2.25);
}

#[test]
fn a_position_between_pixels_is_whole() {
    assert_eq!(at(-3.0).to_whole_pixels(), Some(-3));
    assert_eq!(at(3.0).to_whole_pixels(), Some(3));
    assert_eq!(at(3.5).to_whole_pixels(), None);
}

#[test]
fn a_position_has_to_be_a_finite_number() {
    for position in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(Subpixel::from_pixels(position), None);
    }
}

#[test]
fn rectangles_that_do_not_meet_have_an_empty_intersection() {
    let left = PixelRect {
        left: 0,
        top: 0,
        right: 10,
        bottom: 10,
    };
    let right = PixelRect {
        left: 10,
        right: 20,
        ..left
    };
    assert!(left.intersect(right).is_empty());
    assert_eq!(left.intersect(right).size().area(), 0);
    assert!(!left.is_empty());
    let overlapping = PixelRect { left: 7, ..right };
    assert_eq!(left.intersect(overlapping).size(), PixelSize::new(3, 10));
}

#[test]
fn part_of_a_row_stays_in_its_row() {
    assert_eq!(row_range(10, 2, 3..5), Some(23..25));
    assert_eq!(row_range(10, 2, 3..11), None);
    assert_eq!(row_range(10, usize::MAX, 0..1), None);
}
