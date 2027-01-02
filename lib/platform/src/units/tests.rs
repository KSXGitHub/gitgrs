use super::{pixel_position, pixel_size, point_position, point_size};
use crate::scale::Scale;
use egui::{pos2, vec2};
use gitgrs_raster::PixelSize;
use pretty_assertions::assert_eq;

fn scale(factor: f32) -> Scale {
    Scale::new(factor).unwrap()
}

#[test]
fn a_scaled_window_has_more_pixels_than_points() {
    assert_eq!(
        pixel_size(vec2(100.0, 33.0), scale(1.5)),
        PixelSize::new(150, 50),
    );
    assert_eq!(
        point_size(PixelSize::new(150, 60), scale(1.5)),
        vec2(100.0, 40.0),
    );
    assert_eq!(
        point_position((-15, 30).into(), scale(1.5)),
        pos2(-10.0, 20.0),
    );
    assert_eq!(pixel_position(pos2(-10.0, 20.0), scale(1.5)), (-15, 30));
}

#[test]
fn a_size_that_x_cannot_describe_is_brought_into_range() {
    assert_eq!(
        pixel_size(vec2(0.0, -5.0), scale(1.0)),
        PixelSize::new(1, 1),
    );
    assert_eq!(
        pixel_size(vec2(1e9, 20_000.0), scale(2.0)),
        PixelSize::new(32_767, 32_767),
    );
    assert_eq!(
        pixel_position(pos2(1e9, -1e9), scale(1.0)),
        (i16::MAX, i16::MIN),
    );
}
