use super::{PointerPicture, resize};
use pretty_assertions::assert_eq;
use xcursor::parser::Image;

/// A picture for a height of two pixels, whose pixels have the bytes 1, 2, 3 and so on.
fn picture(width: u32, height: u32) -> Image {
    let count = u8::try_from(width.strict_mul(height)).unwrap();
    Image {
        size: 2,
        width,
        height,
        xhot: 1,
        yhot: 2,
        delay: 0,
        pixels_rgba: (1..=count).flat_map(|byte| [byte; 4]).collect(),
        pixels_argb: Vec::new(),
    }
}

/// Write the pixels with one byte each.
fn bytes(picture: &PointerPicture) -> Vec<u8> {
    picture.pixels.iter().copied().step_by(4).collect()
}

#[test]
fn a_picture_of_the_right_height_stays_as_it_is() {
    let same = resize(&picture(3, 2), 2, 1).unwrap();
    assert_eq!((same.size, same.hotspot), ([3, 2], [1, 2]));
    assert_eq!(bytes(&same), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn a_picture_is_filled_up_to_a_multiple_of_the_scale() {
    let filled = resize(&picture(3, 2), 1, 2).unwrap();
    assert_eq!((filled.size, filled.hotspot), ([4, 2], [0, 1]));
    assert_eq!(bytes(&filled), [1, 2, 3, 0, 4, 5, 6, 0]);
}

#[test]
fn a_picture_that_is_too_small_is_enlarged() {
    let large = resize(&picture(2, 1), 2, 2).unwrap();
    assert_eq!((large.size, large.hotspot), ([4, 2], [1, 2]));
    assert_eq!(bytes(&large), [1, 1, 2, 2, 1, 1, 2, 2]);
}

/// A few bytes could fill the memory otherwise.
#[test]
fn a_picture_that_is_much_larger_than_its_shape_is_left_out() {
    let usual = resize(&picture(8, 1), 24, 2).unwrap();
    assert_eq!(usual.size, [192, 24]);
    assert_eq!(resize(&picture(9, 1), 24, 2), None);
    assert_eq!(resize(&picture(1, 9), 24, 2), None);
}

#[test]
fn a_picture_that_makes_no_sense_is_left_out() {
    assert_eq!(resize(&picture(2, 1), 0, 1), None);
    assert_eq!(resize(&picture(2, 1), 8193, 1), None);
    let without_height = Image {
        size: 0,
        ..picture(2, 1)
    };
    assert_eq!(resize(&without_height, 24, 1), None);
}
