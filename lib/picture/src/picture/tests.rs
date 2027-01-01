use super::{LONGEST_SIDE, Picture};
use crate::Bitmap;
use pretty_assertions::assert_eq;

fn picture(width: u32, height: u32) -> Picture {
    Picture::from(Bitmap::new(width, height, Vec::new()))
}

fn width_for(picture: &Picture, width: f32) -> u32 {
    let (_, bitmap) = picture.level_for(width).unwrap();
    bitmap.width()
}

#[test]
fn a_copy_has_at_least_as_many_pixels_as_are_shown() {
    let picture = picture(1000, 10);
    let widths = [1.0, 125.0, 126.0, 500.0, 501.0, 9000.0].map(|width| width_for(&picture, width));
    assert_eq!(widths, [63, 125, 250, 500, 1000, 1000]);
}

#[test]
fn a_large_picture_keeps_its_size_but_not_its_pixels() {
    let picture = picture(10, LONGEST_SIDE + 1);
    assert_eq!((picture.width(), picture.height()), (10, LONGEST_SIDE + 1));
    assert_eq!(width_for(&picture, 10.0), 5);
}

#[test]
fn a_picture_without_pixels_is_no_problem() {
    assert_eq!(width_for(&picture(0, 0), 10.0), 0);
}
