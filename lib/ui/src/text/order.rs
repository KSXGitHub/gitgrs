use super::cells::{Cell, Column, all_cells};
use crate::bidi::{Base, Controls, Paragraph, has_rtl};
use gitgrs_settings::TabWidth;
use std::ops::Range;

/// A row with more bytes stays in the order of its text, because its letters are put in order
/// in every frame. No row that somebody reads is that long.
const LONGEST: usize = 16 * 1024;

/// A cell, and where it is drawn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Placed {
    pub(super) cell: Cell,
    /// The first of the columns that it takes up on screen.
    pub(super) column: Column,
    pub(super) is_rtl: bool,
}

/// The cells of a line from left to right, if that is not the order in which they are read.
#[derive(Debug)]
pub(super) struct Order {
    cells: Vec<Placed>,
    /// Whether the row begins at the right.
    is_rtl: bool,
}

impl Order {
    /// The order of a part of a row. Nothing if it is that of the text.
    pub(super) fn new(row: &str, part: Range<usize>, tab: TabWidth, base: Base) -> Option<Self> {
        if row.len() > LONGEST || !has_rtl(row) {
            return None;
        }
        let text = row.get(part.clone())?;
        let cells: Vec<Cell> = all_cells(text, tab).collect();
        let paragraph = Paragraph::new(row, base, Controls::Signs);
        let mut placed: Vec<Placed> = Vec::with_capacity(cells.len());
        for run in paragraph.runs(part.clone()) {
            let index = |byte: usize| {
                let byte = byte.saturating_sub(part.start);
                cells.partition_point(|cell| cell.start < byte)
            };
            let within = index(run.bytes.start)..index(run.bytes.end);
            let mut cells = cells.get(within).unwrap_or_default().to_vec();
            if run.is_rtl {
                cells.reverse();
            }
            placed.extend(cells.into_iter().map(|cell| Placed {
                cell,
                column: Column(0),
                is_rtl: run.is_rtl,
            }));
        }
        if paragraph.is_rtl() {
            // The spaces at the end would move the line away from the edge that it begins at.
            let end = text.trim_end().len();
            let spaces = placed.iter().take_while(|placed| placed.cell.start >= end);
            let spaces = spaces.count();
            let letters = placed.iter().skip(spaces);
            let spaces = placed.iter().take(spaces);
            placed = letters.chain(spaces).copied().collect();
        }
        let mut column = Column(0);
        for placed in &mut placed {
            placed.column = column;
            column = column.plus(placed.cell.width);
        }
        Some(Self {
            cells: placed,
            is_rtl: paragraph.is_rtl(),
        })
    }

    pub(super) fn cells(&self) -> &[Placed] {
        &self.cells
    }

    /// The columns on screen that some bytes take up, as few ranges as possible.
    pub(super) fn columns_of(&self, bytes: &Range<usize>) -> Vec<Range<Column>> {
        let cells = self.cells.iter();
        let cells = cells.filter(|placed| placed.cell.start < bytes.end);
        let cells = cells.filter(|placed| placed.cell.end > bytes.start);
        let mut columns: Vec<Range<Column>> = Vec::new();
        for Placed { cell, column, .. } in cells {
            let end = column.plus(cell.width);
            match columns.last_mut() {
                Some(last) if last.end == *column => last.end = end,
                _ => columns.push(*column..end),
            }
        }
        columns
    }

    /// The column that a place on screen would have if the cells were in the order of the text.
    pub(super) fn unordered(&self, column: f32) -> f32 {
        let index = self
            .cells
            .partition_point(|placed| placed.column.plus(placed.cell.width).0 as f32 <= column);
        let Some(Placed {
            cell,
            column: first,
            is_rtl,
        }) = self.cells.get(index)
        else {
            // It is beyond the line.
            return if self.is_rtl { 0.0 } else { f32::MAX };
        };
        let (start, width) = (cell.column.0 as f32, cell.width as f32);
        let into = column - first.0 as f32;
        if *is_rtl {
            // The boundary itself belongs to the cell after this one.
            start + (width - into).clamp(0.0, width - 0.01)
        } else {
            start + into
        }
    }
}

#[cfg(test)]
mod tests;
