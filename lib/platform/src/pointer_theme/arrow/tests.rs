use super::arrow;
use pretty_assertions::assert_eq;

#[test]
fn the_arrow_has_every_pixel_and_points_with_the_first() {
    let arrow = arrow();
    let (pixels, rest) = arrow.pixels_rgba.as_chunks::<4>();
    assert_eq!(rest, []);
    let area = arrow.width.strict_mul(arrow.height);
    assert_eq!(pixels.len(), usize::try_from(area).unwrap());
    assert_eq!((arrow.xhot, arrow.yhot), (0, 0));
    assert_eq!(pixels.first(), Some(&[0, 0, 0, 255]));
    assert_eq!(pixels.last(), Some(&[0; 4]));
}
