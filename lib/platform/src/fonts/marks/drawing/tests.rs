use super::{Part, join};
use egui::{Color32, ColorImage, vec2};
use pretty_assertions::assert_eq;

fn part(left: i32, top: i32, [width, height]: [usize; 2]) -> Part {
    let values = (1_u8..).take(width.strict_mul(height));
    let pixels = values.map(Color32::from_white_alpha).collect();
    Part {
        left,
        top,
        image: ColorImage::new([width, height], pixels),
    }
}

/// With a font size of one, three pixels to each side are near enough.
#[test]
fn what_is_too_far_away_is_cut_off() {
    for (left, top, offset, expected) in [
        (-4, 0, [-3.0, 0.0], [2, 4]),
        (0, -4, [0.0, -3.0], [3, 4]),
        (2, 0, [2.0, 0.0], [1, 3]),
        (0, 2, [0.0, 2.0], [1, 2]),
    ] {
        let joined = join(&[part(left, top, [2, 2])], 1.0, false).unwrap();
        assert_eq!(joined.offset_px, vec2(offset[0], offset[1]));
        let seen = joined.image.pixels().iter().map(Color32::a);
        assert_eq!(seen.collect::<Vec<_>>(), expected);
    }
    assert!(join(&[part(0, 9, [2, 2])], 1.0, false).is_none());
}
