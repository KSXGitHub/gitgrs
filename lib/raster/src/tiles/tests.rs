use super::TileGrid;
use crate::{PixelRect, PixelSize, fingerprint::Fingerprint};
use gitgrs_tiles::TILE;
use pretty_assertions::assert_eq;

const SIZE: PixelSize = PixelSize {
    width: 3 * TILE,
    height: 2 * TILE + 10,
};

/// The damage when the tiles marked with `#` are stale.
fn damage(tiles: [&str; 3]) -> Vec<[u16; 4]> {
    let mut grid = TileGrid::new(SIZE);
    let marks = tiles.iter().flat_map(|row| row.chars());
    for (tile, mark) in grid.tiles.iter_mut().zip(marks) {
        tile.shown = (mark != '#').then_some(Fingerprint::EMPTY);
    }
    grid.damage()
        .into_iter()
        .map(|area| [area.left, area.top, area.right, area.bottom])
        .collect()
}

#[test]
fn neighboring_tiles_are_reported_together() {
    assert_eq!(damage(["...", "...", "..."]), [[0_u16; 4]; 0]);
    assert_eq!(damage(["###", "###", "###"]), [[0, 0, 192, 138]]);
    assert_eq!(damage([".##", ".##", "..."]), [[64, 0, 192, 128]]);
}

#[test]
fn tiles_apart_are_reported_apart() {
    let corners = [[0, 0, 64, 64], [128, 0, 192, 64], [0, 128, 64, 138]];
    assert_eq!(damage(["#.#", "...", "#.."]), corners);
    let steps = [[0, 0, 64, 64], [0, 64, 128, 128], [0, 128, 64, 138]];
    assert_eq!(damage(["#..", "##.", "#.."]), steps);
}

#[test]
fn an_area_reaches_into_every_tile_it_touches() {
    let mut grid = TileGrid::new(SIZE);
    for (area, count) in [
        ([0, 0, 1, 1], 1),
        ([63, 63, 65, 65], 4),
        ([64, 64, 128, 128], 1),
        ([0, 0, 192, 138], 9),
        ([191, 137, 192, 138], 1),
    ] {
        let [left, top, right, bottom] = area;
        let area = PixelRect {
            left,
            top,
            right,
            bottom,
        };
        assert_eq!(grid.under(area).count(), count, "{area:?}");
    }
}
