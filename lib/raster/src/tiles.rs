use crate::{
    PixelRect, PixelSize,
    canvas::{Band, Canvas},
    fingerprint::Fingerprint,
    painting::Painting,
    scene::Command,
    threads::run_all,
};
use gitgrs_tiles::{TILE, TileIndex, TileRange, Tiling};
use std::num::NonZeroUsize;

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
    tiling: Tiling,
    tiles: Vec<Tile>,
}

impl TileGrid {
    pub(crate) fn new(size: PixelSize) -> Self {
        let tiling = Tiling::new(size);
        let count = tiling.row_count().saturating_mul(tiling.column_count());
        let tile = Tile {
            shown: None,
            wanted: Fingerprint::EMPTY,
            commands: Vec::new(),
        };
        Self {
            tiling,
            tiles: vec![tile; count],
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
        let tiling = self.tiling;
        let rows = self.tiles.chunks_exact_mut(tiles_per_row(tiling));
        let jobs = canvas
            .bands(TILE)
            .zip(rows)
            .enumerate()
            .map(|(row, (band, tiles))| RowOfTiles {
                band,
                tiles,
                areas: tiles_of_row(tiling, row),
            });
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
        let TileRange { rows, columns } = self.tiling.under(area);
        self.tiles
            .chunks_exact_mut(tiles_per_row(self.tiling))
            .skip(rows.start)
            .take(rows.len())
            .flat_map(move |row| row.get_mut(columns.clone()).unwrap_or_default())
    }

    /// Where the stale tiles are, in as few rectangles as a simple merge gives.
    fn damage(&self) -> Vec<PixelRect> {
        let mut damage: Vec<PixelRect> = Vec::new();
        let rows = self.tiles.chunks_exact(tiles_per_row(self.tiling));
        for (row, tiles) in rows.enumerate() {
            for run in stale_runs(tiles, tiles_of_row(self.tiling, row)) {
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
struct RowOfTiles<'frame, Areas> {
    band: Band<'frame>,
    tiles: &'frame mut [Tile],
    /// Where each of the tiles is.
    areas: Areas,
}

impl<Areas: Iterator<Item = PixelRect>> RowOfTiles<'_, Areas> {
    fn repaint(mut self, painting: Painting<'_>) {
        for (tile, area) in self.tiles.iter_mut().zip(self.areas) {
            if tile.is_stale() {
                painting.paint(&mut self.band, area, &tile.commands);
                tile.commands.clear();
                tile.shown = Some(tile.wanted);
            }
        }
    }
}

/// At least one, so that an empty canvas can be cut into rows too.
fn tiles_per_row(tiling: Tiling) -> usize {
    tiling.column_count().max(1)
}

/// The pixels of each tile in a row of them.
fn tiles_of_row(tiling: Tiling, row: usize) -> impl Iterator<Item = PixelRect> {
    (0..).map(move |column| tiling.tile(TileIndex { row, column }))
}

/// The stale tiles of a row, with neighbours joined.
fn stale_runs(tiles: &[Tile], areas: impl Iterator<Item = PixelRect>) -> Vec<PixelRect> {
    let mut runs: Vec<PixelRect> = Vec::new();
    let stale = tiles.iter().zip(areas).filter(|(tile, _)| tile.is_stale());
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
