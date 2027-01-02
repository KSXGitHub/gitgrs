use super::pieces;
use gitgrs_raster::PixelRect;
use pretty_assertions::assert_eq;

fn area(left: u16, top: u16, right: u16, bottom: u16) -> PixelRect {
    PixelRect {
        left,
        top,
        right,
        bottom,
    }
}

fn cut(whole: PixelRect, most_pixels: usize) -> Vec<PixelRect> {
    pieces(whole, most_pixels).collect()
}

#[test]
fn an_area_that_fits_stays_whole() {
    let whole = area(3, 5, 13, 15);
    assert_eq!(cut(whole, 100), [whole]);
}

#[test]
fn whole_rows_are_kept_where_they_fit() {
    assert_eq!(
        cut(area(0, 2, 10, 7), 29),
        [area(0, 2, 10, 4), area(0, 4, 10, 6), area(0, 6, 10, 7)],
    );
}

#[test]
fn a_row_that_is_too_long_is_cut() {
    assert_eq!(
        cut(area(1, 0, 8, 2), 3),
        [
            area(1, 0, 4, 1),
            area(4, 0, 7, 1),
            area(7, 0, 8, 1),
            area(1, 1, 4, 2),
            area(4, 1, 7, 2),
            area(7, 1, 8, 2),
        ],
    );
}

#[test]
fn an_empty_area_has_no_pieces() {
    assert_eq!(cut(area(4, 4, 4, 9), 100), []);
    assert_eq!(cut(area(4, 4, 9, 4), 100), []);
}

#[test]
fn a_limit_of_nothing_still_comes_to_an_end() {
    assert_eq!(
        cut(area(0, 0, 2, 1), 0),
        [area(0, 0, 1, 1), area(1, 0, 2, 1)],
    );
}

#[test]
fn an_area_at_the_far_edge_is_covered() {
    let whole = area(u16::MAX - 2, 0, u16::MAX, 1);
    assert_eq!(cut(whole, usize::MAX), [whole]);
}
