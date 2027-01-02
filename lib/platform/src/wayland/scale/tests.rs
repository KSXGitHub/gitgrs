use super::{LogicalPosition, LogicalSize, SurfaceScale};
use crate::{scale::Scale, units::PixelPosition};
use egui::{pos2, vec2};
use gitgrs_raster::PixelSize;
use pretty_assertions::assert_eq;

fn size(width: u16, height: u16) -> LogicalSize {
    LogicalSize { width, height }
}

fn parts(parts: u32) -> SurfaceScale {
    SurfaceScale::from_parts(parts).unwrap()
}

#[test]
fn a_fraction_of_a_pixel_is_rounded_as_the_protocol_says() {
    assert_eq!(
        parts(150).pixel_size(size(400, 301)),
        PixelSize::new(500, 376),
    );
    // 5 times 1.1 is 5.5, which an `f32` does not hold.
    assert_eq!(parts(132).pixel_size(size(5, 4)), PixelSize::new(6, 4));
    assert_eq!(
        parts(960).pixel_size(size(32_767, 1)),
        PixelSize::new(32_767, 8),
    );
    assert_eq!(parts(60).pixel_size(size(1, 10)), PixelSize::new(1, 5));
}

#[test]
fn a_scale_is_brought_into_the_range_of_the_window() {
    assert_eq!(SurfaceScale::from_parts(0), None);
    assert_eq!(parts(1).scale(), Scale::new(0.5).unwrap());
    assert_eq!(parts(u32::MAX).scale(), Scale::new(8.0).unwrap());
    assert_eq!(parts(150).scale(), Scale::new(1.25).unwrap());
    // The pixels of the picture go with the scale that the content is drawn at.
    assert_eq!(
        parts(1).pixel_size(size(400, 300)),
        PixelSize::new(200, 150),
    );
    assert_eq!(
        parts(u32::MAX).pixel_size(size(40, 30)),
        PixelSize::new(320, 240),
    );
    for factor in [i32::MIN, -1, 0] {
        assert_eq!(SurfaceScale::from_factor(factor), None);
    }
    assert_eq!(SurfaceScale::from_factor(2), Some(parts(240)));
    assert_eq!(SurfaceScale::from_factor(i32::MAX), Some(parts(960)));
}

#[test]
fn a_buffer_with_a_whole_scale_has_pixels_enough() {
    assert_eq!(
        [120, 121, 240].map(|number| parts(number).whole()),
        [1, 2, 2],
    );
}

#[test]
fn points_are_told_apart_from_the_unit_of_the_compositor() {
    let chosen = Scale::new(2.0).unwrap();
    let scale = parts(180);
    assert_eq!(
        scale.logical_size(vec2(300.0, 150.0), chosen),
        size(400, 200),
    );
    assert_eq!(scale.logical_size(vec2(-1.0, 1e9), chosen), size(1, 32_767));
    let position = scale.logical_position(pos2(30.0, -15.0), chosen);
    assert_eq!(position, LogicalPosition { left: 40, top: -20 });
    let pixels = scale.pixel_position(10.0, 20.5);
    assert_eq!(pixels, PixelPosition { x: 15.0, y: 30.75 });
}

#[test]
fn a_side_of_zero_or_less_leaves_the_size_to_the_window() {
    assert_eq!(LogicalSize::new(30, 20), Some(size(30, 20)));
    for (width, height) in [(0, 20), (30, 0), (-1, 20), (30, i32::MIN)] {
        assert_eq!(LogicalSize::new(width, height), None);
    }
    assert_eq!(LogicalSize::new(i32::MAX, 1), Some(size(32_767, 1)));
}
