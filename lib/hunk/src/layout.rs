#[cfg(creusot)]
mod logic;
#[cfg(creusot)]
#[expect(dead_code, reason = "a theorem is proved rather than called")]
mod theorems;

use crate::{Block, Hunk, Line, LineRange};
use gitgrs_viewport::{block_at, start_of};
use std::collections::BTreeSet;

#[cfg(creusot)]
use crate::logic::{has_line, least, size};
#[cfg(creusot)]
use creusot_std::{
    invariant::Invariant,
    logic::Int,
    macros::{ensures, invariant, logic, proof_assert, requires, snapshot},
};
#[cfg(creusot)]
use gitgrs_viewport::logic::start;
#[cfg(creusot)]
use logic::{
    all_frame, ends_match, frames, gap_before, gap_side, hunk_side, is_balanced, is_cut,
    is_cut_twice, is_even, is_first, is_row, is_sought, once_if, opens, row_count, rows_of, shows,
    times_in_hunks, times_shown,
};

#[cfg_attr(not(creusot), derive(Debug, Default, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub enum Arrangement {
    /// The removed lines of a block above the added ones.
    #[cfg_attr(not(creusot), default)]
    Unified,
    /// The old text on the left and the new one on the right.
    Split,
}

#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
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
#[cfg_attr(not(creusot), derive(Debug))]
#[derive(Clone, Copy)]
pub struct Folding<'open> {
    /// How many unchanged lines around a change always stay.
    pub context: u32,
    /// The folds that are open, by the index of the block after them.
    pub open: &'open BTreeSet<usize>,
}

/// The rows that show some hunks. A row is computed when it is asked for, so that the
/// memory this takes does not depend on how long the hunks are.
#[cfg_attr(not(creusot), derive(Clone, Debug, Default, Eq, PartialEq))]
pub struct Layout {
    parts: Vec<Part>,
    /// The row after each part.
    ends: Vec<u64>,
}

/// Rows that are alike.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
enum Part {
    Header(usize),
    Unchanged(Gap),
    Changed { index: usize, block: Block },
    Fold { block: usize, gap: Gap },
}

/// The unchanged lines between two blocks.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
struct Gap {
    old: LineRange,
    new: LineRange,
}

/// A gap in three, of which the lines in the middle can be hidden.
#[derive(Clone, Copy)]
struct Folded {
    before: Gap,
    hidden: Gap,
    after: Gap,
}

/// What to look for among the parts.
#[derive(Clone, Copy)]
enum Sought {
    Hunk(usize),
    Block(usize),
}

impl Gap {
    #[cfg_attr(creusot, ensures(is_even(self) ==> is_cut(self, result.0, result.1)))]
    #[cfg_attr(creusot, ensures(size(result.0.old) == least(length@, size(self.old))
        && size(result.0.old) + size(result.1.old) == size(self.old)))]
    fn cut(self, length: u32) -> (Self, Self) {
        let (old_head, old_tail) = self.old.cut(length);
        let (new_head, new_tail) = self.new.cut(length);
        let head = Self {
            old: old_head,
            new: new_head,
        };
        let tail = Self {
            old: old_tail,
            new: new_tail,
        };
        (head, tail)
    }

    /// Hide all lines but the first `kept.0` and the last `kept.1`, if that saves a row.
    #[cfg_attr(creusot, ensures(match result {
        Some(Folded { before, hidden, after }) => size(hidden.old) >= 2
            && size(before.old) == kept.0@ && size(after.old) == kept.1@
            && (is_even(self) ==> is_cut_twice(self, before, hidden, after)),
        None => size(self.old) < kept.0@ + 2 + kept.1@,
    }))]
    fn fold(self, kept: (u32, u32)) -> Option<Folded> {
        let (before, rest) = self.cut(kept.0);
        let hidden = rest.old.len().saturating_sub(kept.1);
        // The fold itself takes a row, so that hiding one line would save none.
        if hidden < 2 {
            return None;
        }
        let (hidden, after) = rest.cut(hidden);
        Some(Folded {
            before,
            hidden,
            after,
        })
    }
}

impl Part {
    #[cfg_attr(creusot, ensures(result@ == rows_of(self)))]
    fn rows(self) -> u32 {
        match self {
            Self::Header(_) | Self::Fold { .. } => 1,
            Self::Unchanged(gap) => gap.old.len(),
            Self::Changed { block, .. } => block.old.len().max(block.new.len()),
        }
    }

    #[cfg_attr(creusot, requires(offset@ < rows_of(self)))]
    #[cfg_attr(creusot, ensures(is_row(result, self, offset@)))]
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

    #[cfg_attr(creusot, ensures(result == is_sought(self, sought)))]
    fn is(self, sought: Sought) -> bool {
        match (self, sought) {
            (Self::Header(hunk), Sought::Hunk(wanted)) => hunk == wanted,
            (Self::Changed { index, .. }, Sought::Block(wanted)) => index == wanted,
            _ => false,
        }
    }
}

#[cfg(creusot)]
impl Invariant for Layout {
    #[logic(open(self))]
    fn invariant(self) -> bool {
        pearlite! { ends_match(self.parts@, self.ends@) }
    }
}

impl Layout {
    /// The blocks have to be the ones that the hunks were made from.
    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
        all_frame(hunks@, blocks@) ==> times_shown(result.parts@, open, in_new, line)
            == times_in_hunks(hunks@, hunks@.len(), in_new, line)))]
    #[must_use]
    pub fn new(hunks: &[Hunk], blocks: &[Block], arrangement: Arrangement) -> Self {
        let mut layout = Self::empty();
        let mut index = 0;
        #[cfg_attr(creusot, invariant(index@ <= hunks@.len()))]
        #[cfg_attr(creusot, invariant(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
            all_frame(hunks@, blocks@) ==> times_shown(layout.parts@, open, in_new, line)
                == times_in_hunks(hunks@, index@, in_new, line)))]
        while index < hunks.len() {
            layout.push(Part::Header(index));
            layout.push_hunk(&hunks[index], blocks, arrangement, None);
            index += 1;
        }
        layout
    }

    /// Show a whole file, which is one hunk, without its header.
    #[cfg_attr(creusot, ensures(forall<in_new: bool, line: Int>
        all_frame(hunks@, blocks@) ==> times_shown(result.parts@, folding.open, in_new, line)
            == times_in_hunks(hunks@, hunks@.len(), in_new, line)))]
    #[must_use]
    pub fn folded(
        hunks: &[Hunk],
        blocks: &[Block],
        arrangement: Arrangement,
        folding: Folding<'_>,
    ) -> Self {
        let mut layout = Self::empty();
        let mut index = 0;
        #[cfg_attr(creusot, invariant(index@ <= hunks@.len()))]
        #[cfg_attr(creusot, invariant(forall<in_new: bool, line: Int>
            all_frame(hunks@, blocks@) ==> times_shown(layout.parts@, folding.open, in_new, line)
                == times_in_hunks(hunks@, index@, in_new, line)))]
        while index < hunks.len() {
            layout.push_hunk(&hunks[index], blocks, arrangement, Some(folding));
            index += 1;
        }
        layout
    }

    #[cfg_attr(creusot, ensures(result.parts@.len() == 0))]
    fn empty() -> Self {
        Self {
            parts: Vec::new(),
            ends: Vec::new(),
        }
    }

    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
        frames(*hunk, blocks@) && opens(folding, open)
            ==> times_shown((^self).parts@, open, in_new, line)
                == times_shown(self.parts@, open, in_new, line)
                    + once_if(has_line(hunk_side(*hunk, in_new), line))))]
    fn push_hunk(
        &mut self,
        hunk: &Hunk,
        blocks: &[Block],
        arrangement: Arrangement,
        folding: Option<Folding<'_>>,
    ) {
        #[cfg(creusot)]
        let before = snapshot! { self.parts@ };
        let (mut old, mut new) = (hunk.old.start, hunk.new.start);
        let mut index = hunk.blocks.start;
        #[cfg_attr(creusot, invariant(frames(*hunk, blocks@) ==> index@ <= hunk.blocks.end@
            && hunk.blocks.start@ <= index@
            && gap_before(*hunk, blocks@, index@).old.start == old
            && gap_before(*hunk, blocks@, index@).new.start == new
            && hunk.old.start.0@ <= old.0@ && hunk.new.start.0@ <= new.0@))]
        #[cfg_attr(creusot, invariant(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
            frames(*hunk, blocks@) && opens(folding, open)
                ==> times_shown(self.parts@, open, in_new, line)
                    == times_shown(*before, open, in_new, line) + once_if(
                        hunk_side(*hunk, in_new).start.0@ <= line
                            && line < if in_new { new.0@ } else { old.0@ })))]
        while index < hunk.blocks.end && index < blocks.len() {
            let block = blocks[index];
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
            let above = if index == hunk.blocks.start {
                0
            } else {
                u32::MAX
            };
            self.push_gap(gap, index, (above, u32::MAX), folding);
            self.push_block(index, block, arrangement);
            (old, new) = (block.old.end, block.new.end);
            index += 1;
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

    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
        times_shown((^self).parts@, open, in_new, line)
            == times_shown(self.parts@, open, in_new, line)
                + once_if(has_line(if in_new { block.new } else { block.old }, line))))]
    fn push_block(&mut self, index: usize, block: Block, arrangement: Arrangement) {
        match arrangement {
            Arrangement::Split => self.push(Part::Changed { index, block }),
            Arrangement::Unified => {
                let nothing = LineRange {
                    start: Line(0),
                    end: Line(0),
                };
                let removed = Block {
                    new: nothing,
                    ..block
                };
                let added = Block {
                    old: nothing,
                    ..block
                };
                self.push(Part::Changed {
                    index,
                    block: removed,
                });
                self.push(Part::Changed {
                    index,
                    block: added,
                });
            }
        }
    }

    /// `kept` is how many lines may stay after the block before the gap, and before the block
    /// after it, if the context asks for that many.
    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
        is_even(gap) && opens(folding, open)
            ==> times_shown((^self).parts@, open, in_new, line)
                == times_shown(self.parts@, open, in_new, line)
                    + once_if(has_line(gap_side(gap, in_new), line))))]
    fn push_gap(&mut self, gap: Gap, block: usize, kept: (u32, u32), folding: Option<Folding<'_>>) {
        let Some(Folding { context, open }) = folding else {
            return self.push(Part::Unchanged(gap));
        };
        let Some(folded) = gap.fold((kept.0.min(context), kept.1.min(context))) else {
            return self.push(Part::Unchanged(gap));
        };
        self.push(Part::Unchanged(folded.before));
        self.push(Part::Fold {
            block,
            gap: folded.hidden,
        });
        if open.contains(&block) {
            let (_, shown) = folded.hidden.cut(1);
            self.push(Part::Unchanged(shown));
        }
        self.push(Part::Unchanged(folded.after));
    }

    /// Add a part, unless it has no rows.
    #[cfg_attr(creusot, ensures((^self).parts@ == if rows_of(part) > 0 {
        self.parts@.snoc(part)
    } else {
        self.parts@
    }))]
    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
        is_balanced(part) ==> times_shown((^self).parts@, open, in_new, line)
            == times_shown(self.parts@, open, in_new, line)
                + once_if(shows(part, open, in_new, line))))]
    fn push(&mut self, part: Part) {
        let rows = part.rows();
        if rows > 0 {
            self.ends.push(self.end().saturating_add(rows.into()));
            #[cfg(creusot)]
            proof_assert! { self.parts@.snoc(part).subsequence(0, self.parts@.len()) == self.parts@ };
            self.parts.push(part);
        }
    }

    /// The row after the last.
    #[cfg_attr(creusot, ensures(result@ == start(self.ends@, self.ends@.len())))]
    fn end(&self) -> u64 {
        start_of(&self.ends, self.ends.len())
    }

    #[cfg_attr(creusot, ensures(result@ == row_count(*self)))]
    #[must_use]
    pub fn row_count(&self) -> usize {
        index_of(self.end()).unwrap_or(usize::MAX)
    }

    /// The row with this index, or `None` past the last.
    #[cfg_attr(creusot, ensures(match result {
        Some(row) => exists<part: Int> 0 <= part && part < self.parts@.len()
            && start(self.ends@, part) <= index@ && index@ < self.ends@[part]@
            && is_row(row, self.parts@[part], index@ - start(self.ends@, part)),
        None => index@ >= row_count(*self),
    }))]
    #[must_use]
    pub fn row(&self, index: usize) -> Option<Row> {
        let index = index as u64;
        let part = block_at(&self.ends, index);
        if part >= self.parts.len() {
            return None;
        }
        let offset = index - start_of(&self.ends, part);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a part has no more rows than a text has lines"
        )]
        let offset = offset as u32;
        Some(self.parts[part].row(offset))
    }

    /// The first row of this block.
    #[cfg_attr(creusot, ensures(is_first(*self, Sought::Block(block), result)))]
    #[must_use]
    pub fn row_of(&self, block: usize) -> Option<usize> {
        self.first(Sought::Block(block))
    }

    /// The row that has the header of this hunk.
    #[cfg_attr(creusot, ensures(is_first(*self, Sought::Hunk(hunk), result)))]
    #[must_use]
    pub fn header_of(&self, hunk: usize) -> Option<usize> {
        self.first(Sought::Hunk(hunk))
    }

    /// The first row of the first part that is sought.
    #[cfg_attr(creusot, ensures(is_first(*self, sought, result)))]
    fn first(&self, sought: Sought) -> Option<usize> {
        let mut part = 0;
        #[cfg_attr(creusot, invariant(part@ <= self.parts@.len()))]
        #[cfg_attr(creusot, invariant(forall<earlier: Int> 0 <= earlier && earlier < part@
            ==> !is_sought(self.parts@[earlier], sought)))]
        while part < self.parts.len() {
            if self.parts[part].is(sought) {
                return index_of(start_of(&self.ends, part));
            }
            part += 1;
        }
        None
    }
}

/// `row` as an index, if it is not too large for one.
#[cfg_attr(creusot, ensures(match result {
    Some(index) => index@ == row@,
    None => row@ > usize::MAX@,
}))]
#[expect(
    clippy::cast_possible_truncation,
    reason = "what an index cannot hold is refused first"
)]
fn index_of(row: u64) -> Option<usize> {
    if row > usize::MAX as u64 {
        None
    } else {
        Some(row as usize)
    }
}
