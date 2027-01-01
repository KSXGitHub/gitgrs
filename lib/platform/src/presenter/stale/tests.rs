use super::{MOST_AREAS, Stale};
use gitgrs_raster::{PixelRect, PixelSize};
use pretty_assertions::assert_eq;

const SIZE: PixelSize = PixelSize {
    width: 1000,
    height: 500,
};

/// A square of two pixels on the diagonal.
fn square(at: u16) -> PixelRect {
    PixelRect {
        left: at,
        top: at,
        right: at.saturating_add(2),
        bottom: at.saturating_add(2),
    }
}

#[test]
fn many_areas_become_the_one_around_them() {
    let mut stale = Stale::default();
    // The first and the last are not the outermost.
    let places = [50, 7].into_iter().chain(100..);
    let few: Vec<_> = places.map(square).take(MOST_AREAS).collect();
    stale.add(few.iter().copied());
    assert_eq!(stale.take_within(SIZE), few);
    stale.add(few);
    stale.add([square(20)]);
    let around = PixelRect {
        left: 7,
        top: 7,
        right: 163,
        bottom: 163,
    };
    assert_eq!(stale.take_within(SIZE), [around]);
}

#[test]
fn what_lies_outside_of_the_canvas_is_left_out() {
    let mut stale = Stale::default();
    stale.add([square(499), square(800)]);
    let inside = PixelRect {
        bottom: 500,
        ..square(499)
    };
    assert_eq!(stale.take_within(SIZE), [inside]);
    assert_eq!(stale.take_within(SIZE), []);
}
