use crate::{Block, Hunk, Line, LineRange};
use gitgrs_viewport::block_at;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Arrangement {
    /// The removed lines of a block above the added ones.
    #[default]
    Unified,
    /// The old text on the left and the new one on the right.
    Split,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Row {
    /// The header of the hunk with this index.
    Header(usize),
    Unchanged {
        old: Line,
        new: Line,
    },
    /// Lines that are in one text alone. Both are present when they are side by side.
    Changed {
        block: usize,
        old: Option<Line>,
        new: Option<Line>,
    },
}

/// The rows that show some hunks. A row is computed when it is asked for, so that the
/// memory this takes does not depend on how long the hunks are.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Layout {
    parts: Vec<Part>,
    /// The row after each part.
    ends: Vec<u64>,
}

/// Rows that are alike.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Part {
    Header(usize),
    Unchanged { old: LineRange, new: LineRange },
    Changed { index: usize, block: Block },
}

impl Part {
    fn rows(self) -> u32 {
        match self {
            Self::Header(_) => 1,
            Self::Unchanged { old, .. } => old.len(),
            Self::Changed { block, .. } => block.old.len().max(block.new.len()),
        }
    }

    fn row(self, offset: u32) -> Row {
        match self {
            Self::Header(hunk) => Row::Header(hunk),
            Self::Unchanged { old, new } => Row::Unchanged {
                old: old.start.plus(offset),
                new: new.start.plus(offset),
            },
            Self::Changed { index, block } => Row::Changed {
                block: index,
                old: block.old.at(offset),
                new: block.new.at(offset),
            },
        }
    }
}

impl Layout {
    /// The blocks have to be the ones that the hunks were made from.
    #[must_use]
    pub fn new(hunks: &[Hunk], blocks: &[Block], arrangement: Arrangement) -> Self {
        let mut layout = Self::default();
        for (index, hunk) in hunks.iter().enumerate() {
            layout.push(Part::Header(index));
            layout.push_hunk(hunk, blocks, arrangement);
        }
        layout
    }

    fn push_hunk(&mut self, hunk: &Hunk, blocks: &[Block], arrangement: Arrangement) {
        let (mut old, mut new) = (hunk.old.start, hunk.new.start);
        let blocks = blocks.iter().enumerate();
        let blocks = blocks.skip(hunk.blocks.start).take(hunk.blocks.len());
        for (index, block) in blocks {
            self.push(Part::Unchanged {
                old: LineRange {
                    start: old,
                    end: block.old.start,
                },
                new: LineRange {
                    start: new,
                    end: block.new.start,
                },
            });
            for block in arrange(*block, arrangement) {
                self.push(Part::Changed { index, block });
            }
            (old, new) = (block.old.end, block.new.end);
        }
        self.push(Part::Unchanged {
            old: LineRange {
                start: old,
                end: hunk.old.end,
            },
            new: LineRange {
                start: new,
                end: hunk.new.end,
            },
        });
    }

    fn push(&mut self, part: Part) {
        let rows = part.rows();
        if rows > 0 {
            self.ends.push(self.end().saturating_add(rows.into()));
            self.parts.push(part);
        }
    }

    fn end(&self) -> u64 {
        self.ends.last().copied().unwrap_or_default()
    }

    #[must_use]
    pub fn row_count(&self) -> usize {
        usize::try_from(self.end()).unwrap_or(usize::MAX)
    }

    /// The row with this index, or `None` past the last.
    #[must_use]
    pub fn row(&self, index: usize) -> Option<Row> {
        let index = index as u64;
        let part = block_at(&self.ends, index);
        let start = self.start_of(part);
        let offset = index.saturating_sub(start);
        // A part has no more rows than a text has lines.
        self.parts.get(part).map(|part| part.row(offset as u32))
    }

    fn start_of(&self, part: usize) -> u64 {
        let previous = part.checked_sub(1);
        previous
            .and_then(|previous| self.ends.get(previous))
            .copied()
            .unwrap_or_default()
    }

    /// The row that has the header of this hunk.
    #[must_use]
    pub fn header_of(&self, hunk: usize) -> Option<usize> {
        let mut parts = self.parts.iter();
        let part = parts.position(|part| *part == Part::Header(hunk))?;
        usize::try_from(self.start_of(part)).ok()
    }
}

fn arrange(block: Block, arrangement: Arrangement) -> Vec<Block> {
    match arrangement {
        Arrangement::Split => vec![block],
        Arrangement::Unified => vec![
            Block {
                new: LineRange::default(),
                ..block
            },
            Block {
                old: LineRange::default(),
                ..block
            },
        ],
    }
}

#[cfg(test)]
mod tests;
