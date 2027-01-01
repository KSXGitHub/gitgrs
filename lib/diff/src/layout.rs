use crate::{Block, Hunk, Line, LineRange};
use gitgrs_viewport::block_at;
use std::collections::BTreeSet;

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
    /// The first of some unchanged lines that can be hidden.
    Fold {
        /// The index of the block after them.
        block: usize,
        old: Line,
        new: Line,
        /// How many there are, this one included.
        lines: u32,
    },
    /// Lines that are in one text alone. Both are present when they are side by side.
    Changed {
        block: usize,
        old: Option<Line>,
        new: Option<Line>,
    },
}

/// Which unchanged lines of a whole file are hidden.
#[derive(Clone, Copy, Debug)]
pub struct Folding<'open> {
    /// How many unchanged lines around a change always stay.
    pub context: u32,
    /// The folds that are open, by the index of the block after them.
    pub open: &'open BTreeSet<usize>,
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
    Unchanged(Gap),
    Changed { index: usize, block: Block },
    Fold { block: usize, gap: Gap },
}

/// The unchanged lines between two blocks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Gap {
    old: LineRange,
    new: LineRange,
}

impl Gap {
    fn cut(self, length: u32) -> (Self, Self) {
        let (old, new) = (self.old.cut(length), self.new.cut(length));
        let of = |old, new| Self { old, new };
        (of(old.0, new.0), of(old.1, new.1))
    }
}

impl Part {
    fn rows(self) -> u32 {
        match self {
            Self::Header(_) | Self::Fold { .. } => 1,
            Self::Unchanged(gap) => gap.old.len(),
            Self::Changed { block, .. } => block.old.len().max(block.new.len()),
        }
    }

    fn row(self, offset: u32) -> Row {
        match self {
            Self::Header(hunk) => Row::Header(hunk),
            Self::Unchanged(gap) => Row::Unchanged {
                old: gap.old.start.plus(offset),
                new: gap.new.start.plus(offset),
            },
            Self::Fold { block, gap } => Row::Fold {
                block,
                old: gap.old.start,
                new: gap.new.start,
                lines: gap.old.len(),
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
            layout.push_hunk(hunk, blocks, arrangement, None);
        }
        layout
    }

    /// Show a whole file, which is one hunk, without its header.
    #[must_use]
    pub fn folded(
        hunks: &[Hunk],
        blocks: &[Block],
        arrangement: Arrangement,
        folding: Folding<'_>,
    ) -> Self {
        let mut layout = Self::default();
        for hunk in hunks {
            layout.push_hunk(hunk, blocks, arrangement, Some(folding));
        }
        layout
    }

    fn push_hunk(
        &mut self,
        hunk: &Hunk,
        blocks: &[Block],
        arrangement: Arrangement,
        folding: Option<Folding<'_>>,
    ) {
        let (mut old, mut new) = (hunk.old.start, hunk.new.start);
        let blocks = blocks.iter().enumerate();
        let blocks = blocks.skip(hunk.blocks.start).take(hunk.blocks.len());
        for (index, block) in blocks {
            let gap = Gap {
                old: LineRange {
                    start: old,
                    end: block.old.start,
                },
                new: LineRange {
                    start: new,
                    end: block.new.start,
                },
            };
            let before = if index == hunk.blocks.start {
                0
            } else {
                u32::MAX
            };
            self.push_gap(gap, index, (before, u32::MAX), folding);
            for block in arrange(*block, arrangement) {
                self.push(Part::Changed { index, block });
            }
            (old, new) = (block.old.end, block.new.end);
        }
        let gap = Gap {
            old: LineRange {
                start: old,
                end: hunk.old.end,
            },
            new: LineRange {
                start: new,
                end: hunk.new.end,
            },
        };
        self.push_gap(gap, hunk.blocks.end, (u32::MAX, 0), folding);
    }

    /// `kept` is how many lines may stay after the block before the gap, and before the block
    /// after it, if the context asks for that many.
    fn push_gap(&mut self, gap: Gap, block: usize, kept: (u32, u32), folding: Option<Folding<'_>>) {
        let Some(Folding { context, open }) = folding else {
            return self.push(Part::Unchanged(gap));
        };
        let (before, rest) = gap.cut(kept.0.min(context));
        let hidden = rest.old.len().saturating_sub(kept.1.min(context));
        // The fold itself takes a row, so that hiding one line would save none.
        if hidden < 2 {
            return self.push(Part::Unchanged(gap));
        }
        let (hidden, after) = rest.cut(hidden);
        self.push(Part::Unchanged(before));
        self.push(Part::Fold { block, gap: hidden });
        if open.contains(&block) {
            let (_, shown) = hidden.cut(1);
            self.push(Part::Unchanged(shown));
        }
        self.push(Part::Unchanged(after));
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

    /// The first row of this block.
    #[must_use]
    pub fn row_of(&self, block: usize) -> Option<usize> {
        let is_block = |part: &Part| matches!(part, Part::Changed { index, .. } if *index == block);
        let part = self.parts.iter().position(is_block)?;
        usize::try_from(self.start_of(part)).ok()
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
