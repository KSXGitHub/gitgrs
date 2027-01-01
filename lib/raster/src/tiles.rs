use crate::{
    PixelRect, PixelSize,
    canvas::{Band, Canvas},
    fingerprint::Fingerprint,
    painting::Painting,
    scene::Command,
    threads::run_all,
};
use std::{num::NonZeroUsize, ops::Range};

/// The side of the square tiles that the canvas is repainted in.
const TILE: u16 = 64;

/// Fewer stale tiles than this are painted faster than a thread starts.
const TILES_WORTH_A_THREAD: usize = 24;

#[derive(Clone, Debug)]
struct Tile {
    /// What the canvas shows here. Nothing until it is painted for the first time.
    shown: Option<Fingerprint>,
    wanted: Fingerprint,
    /// What paints the tile anew, as indices, if it is stale.
    commands: Vec<u32>,
}

impl Tile {
    fn is_stale(&self) -> bool {
        self.shown != Some(self.wanted)
    }
}

/// The tiles of a canvas, row after row.
#[derive(Debug)]
pub(crate) struct TileGrid {
    size: PixelSize,
    tiles: Vec<Tile>,
}

impl TileGrid {
    pub(crate) fn new(size: PixelSize) -> Self {
        let columns = usize::from(size.width.div_ceil(TILE));
        let rows = usize::from(size.height.div_ceil(TILE));
        let tile = Tile {
            shown: None,
            wanted: Fingerprint::EMPTY,
            commands: Vec::new(),
        };
        Self {
            size,
            tiles: vec![tile; columns.saturating_mul(rows)],
        }
    }

    /// Repaint the tiles that `painting` changes, and return where they are.
    pub(crate) fn repaint(
        &mut self,
        canvas: &mut Canvas,
        painting: Painting<'_>,
        threads: NonZeroUsize,
    ) -> Vec<PixelRect> {
        self.compare(painting);
        let stale = self.tiles.iter().filter(|tile| tile.is_stale()).count();
        if stale == 0 {
            return Vec::new();
        }
        self.distribute(painting.commands);
        let damage = self.damage();
        let threads = if stale < TILES_WORTH_A_THREAD {
            NonZeroUsize::MIN
        } else {
            threads
        };
        let rows = self.tiles.chunks_exact_mut(tiles_per_row(self.size));
        let jobs = canvas
            .bands(TILE)
            .zip(rows)
            .zip(tile_rows(self.size))
            .map(|((band, tiles), area)| RowOfTiles { band, tiles, area });
        run_all(jobs.collect(), threads, |row| row.repaint(painting));
        damage
    }

    fn compare(&mut self, painting: Painting<'_>) {
        let background = Fingerprint::EMPTY.with(u64::from(painting.background.bits()));
        for tile in &mut self.tiles {
            tile.wanted = background;
        }
        for command in painting.commands {
            for tile in self.under(command.area) {
                tile.wanted = tile.wanted.with_fingerprint(command.fingerprint);
            }
        }
    }

    fn distribute(&mut self, commands: &[Command]) {
        for (index, command) in (0..).zip(commands) {
            for tile in self.under(command.area).filter(|tile| tile.is_stale()) {
                tile.commands.push(index);
            }
        }
    }

    /// The tiles that an area reaches into.
    fn under(&mut self, area: PixelRect) -> impl Iterator<Item = &mut Tile> {
        let rows = tiles_along(area.rows());
        let columns = tiles_along(area.columns());
        self.tiles
            .chunks_exact_mut(tiles_per_row(self.size))
            .skip(rows.start)
            .take(rows.len())
            .flat_map(move |row| row.get_mut(columns.clone()).unwrap_or_default())
    }

    /// Where the stale tiles are, in as few rectangles as a simple merge gives.
    fn damage(&self) -> Vec<PixelRect> {
        let mut damage: Vec<PixelRect> = Vec::new();
        let rows = self.tiles.chunks_exact(tiles_per_row(self.size));
        for (tiles, area) in rows.zip(tile_rows(self.size)) {
            for run in stale_runs(tiles, area) {
                let above = damage
                    .iter_mut()
                    .rev()
                    .filter(|rect| rect.bottom == run.top)
                    .find(|rect| rect.columns() == run.columns());
                match above {
                    Some(above) => above.bottom = run.bottom,
                    None => damage.push(run),
                }
            }
        }
        damage
    }
}

/// The tiles whose pixels lie in one [`Band`].
struct RowOfTiles<'frame> {
    band: Band<'frame>,
    tiles: &'frame mut [Tile],
    area: PixelRect,
}

impl RowOfTiles<'_> {
    fn repaint(mut self, painting: Painting<'_>) {
        for (tile, area) in self.tiles.iter_mut().zip(tiles_of_row(self.area)) {
            if tile.is_stale() {
                painting.paint(&mut self.band, area, &tile.commands);
                tile.commands.clear();
                tile.shown = Some(tile.wanted);
            }
        }
    }
}

/// At least one, so that an empty canvas can be cut into rows too.
fn tiles_per_row(size: PixelSize) -> usize {
    usize::from(size.width.div_ceil(TILE)).max(1)
}

/// The tiles that a range of pixels reaches into.
fn tiles_along(pixels: Range<u16>) -> Range<usize> {
    usize::from(pixels.start / TILE)..usize::from(pixels.end.div_ceil(TILE))
}

/// The pixels of each row of tiles.
fn tile_rows(size: PixelSize) -> impl Iterator<Item = PixelRect> {
    let canvas = PixelRect::from(size);
    steps(canvas.rows()).map(move |rows| PixelRect {
        top: rows.start,
        bottom: rows.end,
        ..canvas
    })
}

/// The pixels of each tile in a row of them.
fn tiles_of_row(row: PixelRect) -> impl Iterator<Item = PixelRect> {
    steps(row.columns()).map(move |columns| PixelRect {
        left: columns.start,
        right: columns.end,
        ..row
    })
}

fn steps(pixels: Range<u16>) -> impl Iterator<Item = Range<u16>> {
    pixels
        .clone()
        .step_by(usize::from(TILE))
        .map(move |start| start..start.saturating_add(TILE).min(pixels.end))
}

/// The stale tiles of a row, with neighbours joined.
fn stale_runs(tiles: &[Tile], row: PixelRect) -> Vec<PixelRect> {
    let mut runs: Vec<PixelRect> = Vec::new();
    let stale = tiles
        .iter()
        .zip(tiles_of_row(row))
        .filter(|(tile, _)| tile.is_stale());
    for (_, area) in stale {
        match runs.last_mut() {
            Some(last) if last.right == area.left => last.right = area.right,
            _ => runs.push(area),
        }
    }
    runs
}

#[cfg(test)]
mod tests;
