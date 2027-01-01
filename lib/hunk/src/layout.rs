mod fold;
#[cfg(creusot)]
mod lemmas;
#[cfg(creusot)]
mod logic;
mod lookup;
#[cfg(creusot)]
mod order;
mod part;
#[cfg(creusot)]
#[expect(dead_code, reason = "a theorem is proved rather than called")]
mod theorems;

use crate::{Block, Hunk, Line, LineRange};
use gitgrs_viewport::start_of;
use part::{Gap, Part};
use std::collections::BTreeSet;

#[cfg(creusot)]
use crate::logic::has_line;
#[cfg(creusot)]
use creusot_std::{
    invariant::Invariant,
    logic::Int,
    macros::{ensures, invariant, logic, proof_assert, requires, snapshot},
};
#[cfg(creusot)]
use gitgrs_viewport::logic::start;
#[cfg(creusot)]
use lemmas::{
    a_block_in_two_is_in_order, a_block_is_in_order, a_header_is_in_order,
    a_hidden_gap_leaves_the_context, a_place_further_down_is_below,
};
#[cfg(creusot)]
use logic::{
    adds_gap, all_frame, are_placed, ends_match, frames, gap_before, gap_side, hunk_side,
    is_arranged, is_balanced, is_even, is_hidden_from, is_longer, is_placed, is_reached,
    leaves_context, once_if, opens, pushed, shows, times_in_hunks, times_shown,
};
#[cfg(creusot)]
use order::{
    all_follow, ascend, is_in_order, is_ordered_above, is_ordered_below, place_above, place_after,
    place_below,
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
    #[cfg_attr(creusot, ensures(all_frame(hunks@, blocks@)
        ==> are_placed(result.parts@, hunks@, blocks@, (arrangement, None))))]
    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>>
        all_frame(hunks@, blocks@) && all_follow(hunks@) ==> ascend(result.parts@, open)))]
    #[must_use]
    pub fn new(hunks: &[Hunk], blocks: &[Block], arrangement: Arrangement) -> Self {
        let mut layout = Self::empty();
        let mut index = 0;
        #[cfg_attr(creusot, invariant(index@ <= hunks@.len()))]
        #[cfg_attr(creusot, invariant(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
            all_frame(hunks@, blocks@) ==> times_shown(layout.parts@, open, in_new, line)
                == times_in_hunks(hunks@, index@, in_new, line)))]
        #[cfg_attr(creusot, invariant(all_frame(hunks@, blocks@)
            ==> are_placed(layout.parts@, hunks@, blocks@, (arrangement, None))))]
        #[cfg_attr(creusot, invariant(forall<open: &BTreeSet<usize>>
            all_frame(hunks@, blocks@) && all_follow(hunks@)
                ==> is_in_order(layout.parts@, open, place_after(hunks@, index@))))]
        while index < hunks.len() {
            #[cfg(creusot)]
            let above = snapshot! { layout.parts@ };
            layout.push(Part::Header(index));
            #[cfg(creusot)]
            proof_assert! {
                forall<open: &BTreeSet<usize>> all_follow(hunks@)
                    && is_in_order(*above, open, place_after(hunks@, index@)) ==> {
                        let place = place_after(hunks@, index@);
                        let further = place_above(hunks@[index@]);
                        a_place_further_down_is_below(*above, open, place, further);
                        a_header_is_in_order(*above, open, further, index);
                        is_in_order(layout.parts@, open, further)
                    }
            };
            layout.push_hunk(&hunks[index], blocks, arrangement, None);
            index += 1;
        }
        layout
    }

    /// Show a whole file, which is one hunk, without its header.
    #[cfg_attr(creusot, ensures(forall<in_new: bool, line: Int>
        all_frame(hunks@, blocks@) ==> times_shown(result.parts@, folding.open, in_new, line)
            == times_in_hunks(hunks@, hunks@.len(), in_new, line)))]
    #[cfg_attr(creusot, ensures(all_frame(hunks@, blocks@)
        ==> are_placed(result.parts@, hunks@, blocks@, (arrangement, Some(folding)))))]
    #[cfg_attr(creusot, ensures(all_frame(hunks@, blocks@) && all_follow(hunks@)
        ==> ascend(result.parts@, folding.open)))]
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
        #[cfg_attr(creusot, invariant(all_frame(hunks@, blocks@)
            ==> are_placed(layout.parts@, hunks@, blocks@, (arrangement, Some(folding)))))]
        #[cfg_attr(creusot, invariant(all_frame(hunks@, blocks@) && all_follow(hunks@)
            ==> is_in_order(layout.parts@, folding.open, place_after(hunks@, index@))))]
        while index < hunks.len() {
            #[cfg(creusot)]
            proof_assert! {
                all_follow(hunks@)
                    && is_in_order(layout.parts@, folding.open, place_after(hunks@, index@)) ==> {
                        a_place_further_down_is_below(
                            layout.parts@, folding.open, place_after(hunks@, index@),
                            place_above(hunks@[index@]));
                        is_in_order(layout.parts@, folding.open, place_above(hunks@[index@]))
                    }
            };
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
    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>>
        frames(*hunk, blocks@) && opens(folding, open)
            && is_in_order(self.parts@, open, place_above(*hunk))
            ==> is_in_order((^self).parts@, open, place_below(*hunk))))]
    #[cfg_attr(creusot, ensures(is_longer(self.parts@, (^self).parts@)))]
    #[cfg_attr(creusot, ensures(forall<part: Int> frames(*hunk, blocks@)
        && self.parts@.len() <= part && part < (^self).parts@.len()
        ==> is_placed((^self).parts@[part], *hunk, blocks@, (arrangement, folding))))]
    fn push_hunk(
        &mut self,
        hunk: &Hunk,
        blocks: &[Block],
        arrangement: Arrangement,
        folding: Option<Folding<'_>>,
    ) {
        #[cfg(creusot)]
        let before = snapshot! { self.parts@ };
        let mut index = hunk.blocks.start;
        #[cfg_attr(creusot, invariant(hunk.blocks.start@ <= index@
            && (index@ <= blocks@.len() || index == hunk.blocks.start)))]
        #[cfg_attr(creusot, invariant(frames(*hunk, blocks@)
            ==> hunk.blocks.start@ <= index@ && index@ <= hunk.blocks.end@
                && is_reached(*hunk, gap_before(*hunk, blocks@, index@))))]
        #[cfg_attr(creusot, invariant(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
            frames(*hunk, blocks@) && opens(folding, open)
                ==> times_shown(self.parts@, open, in_new, line)
                    == times_shown(*before, open, in_new, line) + once_if(
                        hunk_side(*hunk, in_new).start.0@ <= line && line
                            < gap_side(gap_before(*hunk, blocks@, index@), in_new).start.0@)))]
        #[cfg_attr(creusot, invariant(forall<open: &BTreeSet<usize>>
            frames(*hunk, blocks@) && opens(folding, open)
                && is_in_order(*before, open, place_above(*hunk))
                ==> is_in_order(self.parts@, open, {
                    let gap = gap_before(*hunk, blocks@, index@);
                    (gap.old.start.0@, gap.new.start.0@, index@)
                })))]
        #[cfg_attr(creusot, invariant(is_longer(*before, self.parts@)))]
        #[cfg_attr(creusot, invariant(forall<part: Int> frames(*hunk, blocks@)
            && before.len() <= part && part < self.parts@.len()
            ==> is_placed(self.parts@[part], *hunk, blocks@, (arrangement, folding))))]
        while index < hunk.blocks.end && index < blocks.len() {
            let above = if index == hunk.blocks.start {
                0
            } else {
                u32::MAX
            };
            self.push_gap_above((hunk, blocks), index, (above, u32::MAX), folding);
            self.push_block(index, blocks[index], arrangement);
            index += 1;
        }
        self.push_gap_above((hunk, blocks), index, (u32::MAX, 0), folding);
    }

    /// Show the lines of a hunk between the block before `index` and that one.
    #[cfg_attr(creusot, requires(hunk.0.blocks.start@ <= index@ && index@ <= hunk.1@.len()
        || index == hunk.0.blocks.start))]
    #[cfg_attr(creusot, requires(index@ > hunk.0.blocks.start@ ==> kept.0 == u32::MAX))]
    #[cfg_attr(creusot, requires(index@ < hunk.0.blocks.end@ && index@ < hunk.1@.len()
        ==> kept.1 == u32::MAX))]
    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>>
        frames(*hunk.0, hunk.1@) && index@ <= hunk.0.blocks.end@ && opens(folding, open)
            ==> adds_gap(self.parts@, (^self).parts@, open,
                gap_before(*hunk.0, hunk.1@, index@))))]
    #[cfg_attr(creusot, ensures(is_longer(self.parts@, (^self).parts@)))]
    #[cfg_attr(creusot, ensures(forall<part: Int, arrangement: Arrangement>
        frames(*hunk.0, hunk.1@) && index@ <= hunk.0.blocks.end@
            && self.parts@.len() <= part && part < (^self).parts@.len()
            ==> is_placed((^self).parts@[part], *hunk.0, hunk.1@, (arrangement, folding))))]
    fn push_gap_above(
        &mut self,
        hunk: (&Hunk, &[Block]),
        index: usize,
        kept: (u32, u32),
        folding: Option<Folding<'_>>,
    ) {
        let (hunk, blocks) = hunk;
        let (old_start, new_start) = if index > hunk.blocks.start {
            (blocks[index - 1].old.end, blocks[index - 1].new.end)
        } else {
            (hunk.old.start, hunk.new.start)
        };
        let (old_end, new_end) = if index < hunk.blocks.end && index < blocks.len() {
            (blocks[index].old.start, blocks[index].new.start)
        } else {
            (hunk.old.end, hunk.new.end)
        };
        let gap = Gap {
            old: LineRange {
                start: old_start,
                end: old_end,
            },
            new: LineRange {
                start: new_start,
                end: new_end,
            },
        };
        #[cfg(creusot)]
        proof_assert! {
            frames(*hunk, blocks@) && index@ <= hunk.blocks.end@
                ==> gap == gap_before(*hunk, blocks@, index@) && is_even(gap)
        };
        self.push_gap(gap, index, kept, folding);
        #[cfg(creusot)]
        proof_assert! {
            frames(*hunk, blocks@) && index@ <= hunk.blocks.end@ ==> {
                a_hidden_gap_leaves_the_context(*hunk, blocks@, index@, kept, folding);
                forall<hidden: Gap> is_hidden_from(hidden, gap, kept, folding)
                    ==> leaves_context(hidden, *hunk, blocks@, folding)
            }
        };
    }

    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
        times_shown((^self).parts@, open, in_new, line)
            == times_shown(self.parts@, open, in_new, line)
                + once_if(has_line(if in_new { block.new } else { block.old }, line))))]
    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>>
        is_ordered_above(self.parts@, open, block, index)
            ==> is_ordered_below((^self).parts@, open, block, index)))]
    #[cfg_attr(creusot, ensures(is_longer(self.parts@, (^self).parts@)))]
    #[cfg_attr(creusot, ensures(forall<part: Int>
        self.parts@.len() <= part && part < (^self).parts@.len()
            ==> match (^self).parts@[part] {
                Part::Changed { index: shown, block: lines } => shown == index
                    && is_arranged(lines, block, arrangement),
                _ => false,
            }))]
    fn push_block(&mut self, index: usize, block: Block, arrangement: Arrangement) {
        match arrangement {
            Arrangement::Split => {
                #[cfg(creusot)]
                proof_assert! {
                    forall<open: &BTreeSet<usize>> is_ordered_above(self.parts@, open, block, index) ==> {
                        a_block_is_in_order(self.parts@, open, index, block, block);
                        is_ordered_below(
                            pushed(self.parts@, Part::Changed { index, block }), open, block, index)
                    }
                };
                self.push(Part::Changed { index, block });
            }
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
                #[cfg(creusot)]
                let start = snapshot! { self.parts@ };
                self.push(Part::Changed {
                    index,
                    block: removed,
                });
                self.push(Part::Changed {
                    index,
                    block: added,
                });
                #[cfg(creusot)]
                proof_assert! {
                    forall<open: &BTreeSet<usize>> is_ordered_above(*start, open, block, index) ==> {
                        a_block_in_two_is_in_order(*start, open, index, block, (removed, added));
                        is_ordered_below(self.parts@, open, block, index)
                    }
                };
            }
        }
    }

    /// Add a part, unless it has no rows.
    #[cfg_attr(creusot, ensures((^self).parts@ == pushed(self.parts@, part)))]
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
}
