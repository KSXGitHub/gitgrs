use super::Bitmap;
use crate::PictureError;
use pretty_assertions::assert_eq;

const BLACK: [u8; 4] = [0, 0, 0, 255];

fn grey(values: &[u8], width: u32) -> Bitmap {
    let pixels: Vec<_> = values
        .iter()
        .map(|value| [*value, *value, *value, 255])
        .collect();
    let height = u32::try_from(pixels.len()).unwrap() / width;
    Bitmap::new(width, height, pixels)
}

#[test]
fn a_half_is_made_of_the_average_of_four_pixels() {
    let half = grey(&[0, 100, 20, 200, 60, 80], 2).halved();
    assert_eq!(half, grey(&[80, 70], 1));
}

#[test]
fn an_odd_column_counts_twice() {
    let half = grey(&[10, 30, 50], 3).halved();
    assert_eq!(half, grey(&[20, 50], 2));
}

#[test]
fn what_is_the_same_is_black() {
    let picture = grey(&[7, 200], 2);
    assert_eq!(
        picture.difference(&picture).unwrap().pixels(),
        [BLACK, BLACK],
    );
}

#[test]
fn a_difference_is_as_large_as_the_larger_picture() {
    let difference = grey(&[10, 20], 2).difference(&grey(&[13, 7], 1));
    let difference = difference.unwrap();
    assert_eq!((difference.width(), difference.height()), (2, 2));
    let white = [255; 4];
    let expected = [[3, 3, 3, 255], white, white, BLACK];
    assert_eq!(difference.pixels(), expected);
}

/// Each of the pictures has ten thousand pixels.
#[test]
fn a_difference_that_would_be_too_large_is_refused() {
    let wide = Bitmap::new(10_000, 1, Vec::new());
    let high = Bitmap::new(1, 10_000, Vec::new());
    let expected = PictureError::TooLarge {
        width: 10_000,
        height: 10_000,
    };
    assert_eq!(wide.difference(&high), Err(expected));
}
