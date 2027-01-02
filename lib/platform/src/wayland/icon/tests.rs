use super::{Place, lay_out};
use egui::{Color32, ColorImage};
use pretty_assertions::assert_eq;

#[test]
fn square_pictures_follow_one_another() {
    let red = Color32::from_rgb(255, 0, 0);
    let half_blue = Color32::from_rgba_premultiplied(0, 0, 128, 128);
    let pictures = [
        ColorImage::filled([2, 2], red),
        ColorImage::filled([2, 1], red),
        ColorImage::filled([257, 257], red),
        ColorImage::filled([0, 0], red),
        ColorImage::filled([1, 1], half_blue),
    ];
    let (bytes, places) = lay_out(&pictures);
    let expected = [
        Place { offset: 0, side: 2 },
        Place {
            offset: 16,
            side: 1,
        },
    ];
    assert_eq!(places, expected);
    assert_eq!(
        bytes,
        [[0, 0, 255, 255].repeat(4), vec![128, 0, 0, 128]].concat(),
    );
}
