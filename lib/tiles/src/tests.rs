use crate::{PixelRect, PixelSize, TILE, TileIndex, TileRange, Tiling};
use pretty_assertions::assert_eq;

const TILING: Tiling = Tiling {
    canvas: PixelSize {
        width: 3 * TILE,
        height: 2 * TILE + 10,
    },
};

fn rect([left, top, right, bottom]: [u16; 4]) -> PixelRect {
    PixelRect {
        left,
        top,
        right,
        bottom,
    }
}

#[test]
fn a_tile_ends_where_the_canvas_does() {
    assert_eq!((TILING.row_count(), TILING.column_count()), (3, 3));
    let tile = |row, column| TILING.tile(TileIndex { row, column });
    assert_eq!(tile(0, 0), rect([0, 0, 64, 64]));
    assert_eq!(tile(2, 1), rect([64, 128, 128, 138]));
    assert!(tile(3, 0).is_empty());
    assert!(tile(0, usize::MAX).is_empty());
}

#[test]
fn a_canvas_without_pixels_has_no_tiles() {
    let tiling = Tiling::new(PixelSize::default());
    assert_eq!((tiling.row_count(), tiling.column_count()), (0, 0));
}

#[test]
fn an_area_is_over_every_tile_that_it_touches() {
    for (area, rows, columns) in [
        ([0, 0, 1, 1], 0..1, 0..1),
        ([63, 63, 65, 65], 0..2, 0..2),
        ([64, 64, 128, 128], 1..2, 1..2),
        ([0, 0, 192, 138], 0..3, 0..3),
        ([191, 137, 192, 138], 2..3, 2..3),
        ([190, 0, 999, 999], 0..3, 2..3),
        ([70, 0, 70, 10], 0..0, 0..0),
        ([200, 0, 210, 10], 0..0, 0..0),
    ] {
        let tiles = TileRange { rows, columns };
        assert_eq!(TILING.under(rect(area)), tiles, "{area:?}");
    }
}
