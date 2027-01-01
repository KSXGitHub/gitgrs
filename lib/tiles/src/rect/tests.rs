use crate::{PixelRect, PixelSize};
use pretty_assertions::assert_eq;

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
