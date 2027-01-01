//! What the contracts of a [`Layout`] are stated in.

use super::{Folding, Gap, Layout, Part, Row, Sought};
use crate::{
    Block, Hunk, Line, LineRange,
    logic::{has_line, least, size},
};
use creusot_std::{
    logic::{Int, Seq},
    macros::{ensures, extern_spec, logic, requires, variant},
};
use gitgrs_viewport::logic::{sorted, start};
use std::{alloc::Allocator, borrow::Borrow, collections::BTreeSet};

/// Whether `value` is in `set`.
#[logic(opaque)]
pub fn is_member<Item, Alloc: Allocator + Clone, Value: ?Sized>(
    _set: BTreeSet<Item, Alloc>,
    _value: &Value,
) -> bool {
    dead
}

extern_spec! {
    impl<Item, Alloc: Allocator + Clone> BTreeSet<Item, Alloc> {
        #[ensures(result == is_member(*self, value))]
        fn contains<Value: ?Sized + Ord>(&self, value: &Value) -> bool
        where
            Item: Borrow<Value> + Ord;
    }
}

/// Whether `open` are the folds that `folding` opens. Without folding there are none, and any
/// set will do.
#[logic(open(super))]
pub fn opens(folding: Option<Folding>, open: &BTreeSet<usize>) -> bool {
    match folding {
        Some(folding) => folding.open == open,
        None => true,
    }
}

#[logic(open(super))]
pub fn hunk_side(hunk: Hunk, in_new: bool) -> LineRange {
    if in_new { hunk.new } else { hunk.old }
}

#[logic(open(super))]
pub fn gap_side(gap: Gap, in_new: bool) -> LineRange {
    if in_new { gap.new } else { gap.old }
}

/// Whether a gap has as many lines in both texts.
#[logic(open(super))]
pub fn is_even(gap: Gap) -> bool {
    pearlite! {
        gap.old.start.0@ <= gap.old.end.0@ && gap.new.start.0@ <= gap.new.end.0@
            && size(gap.old) == size(gap.new)
    }
}

/// Whether `head` and `tail` are `whole`, one after the other.
#[logic(open(super))]
pub fn is_cut(whole: Gap, head: Gap, tail: Gap) -> bool {
    is_even(head)
        && is_even(tail)
        && head.old.start == whole.old.start
        && head.new.start == whole.new.start
        && head.old.end == tail.old.start
        && head.new.end == tail.new.start
        && tail.old.end == whole.old.end
        && tail.new.end == whole.new.end
}

/// Whether `before`, `hidden` and `after` are `whole`, one after the other.
#[logic(open(super))]
pub fn is_cut_twice(whole: Gap, before: Gap, hidden: Gap, after: Gap) -> bool {
    is_even(before)
        && is_even(hidden)
        && is_even(after)
        && before.old.start == whole.old.start
        && before.new.start == whole.new.start
        && before.old.end == hidden.old.start
        && before.new.end == hidden.new.start
        && hidden.old.end == after.old.start
        && hidden.new.end == after.new.start
        && after.old.end == whole.old.end
        && after.new.end == whole.new.end
}

/// The unchanged lines of `hunk` between the block before `index` and that one.
#[logic(open(super))]
pub fn gap_before(hunk: Hunk, blocks: Seq<Block>, index: Int) -> Gap {
    pearlite! {
        let is_first = index == hunk.blocks.start@;
        let is_last = index == hunk.blocks.end@;
        let above = blocks[index - 1];
        let below = blocks[index];
        Gap {
            old: LineRange {
                start: if is_first { hunk.old.start } else { above.old.end },
                end: if is_last { hunk.old.end } else { below.old.start },
            },
            new: LineRange {
                start: if is_first { hunk.new.start } else { above.new.end },
                end: if is_last { hunk.new.end } else { below.new.start },
            },
        }
    }
}

/// Whether the blocks of `hunk` are in order in it, with as many lines between them in one
/// text as in the other.
#[logic(open(super))]
pub fn frames(hunk: Hunk, blocks: Seq<Block>) -> bool {
    pearlite! {
        hunk.blocks.start@ <= hunk.blocks.end@ && hunk.blocks.end@ <= blocks.len()
            && (forall<index: Int> hunk.blocks.start@ <= index && index <= hunk.blocks.end@
                ==> is_even(gap_before(hunk, blocks, index)))
            && (forall<index: Int> hunk.blocks.start@ <= index && index < hunk.blocks.end@
                ==> blocks[index].old.start.0@ <= blocks[index].old.end.0@
                    && blocks[index].new.start.0@ <= blocks[index].new.end.0@)
    }
}

#[logic(open(super))]
pub fn all_frame(hunks: Seq<Hunk>, blocks: Seq<Block>) -> bool {
    pearlite! {
        forall<hunk: Int> 0 <= hunk && hunk < hunks.len() ==> frames(hunks[hunk], blocks)
    }
}

#[logic(open(super))]
pub fn rows_of(part: Part) -> Int {
    match part {
        Part::Header(_) | Part::Fold { .. } => 1,
        Part::Unchanged(gap) => size(gap.old),
        Part::Changed { block, .. } => {
            if size(block.old) < size(block.new) {
                size(block.new)
            } else {
                size(block.old)
            }
        }
    }
}

/// Whether a part has as many unchanged lines in both texts.
#[logic(open(super))]
pub fn is_balanced(part: Part) -> bool {
    match part {
        Part::Unchanged(gap) | Part::Fold { gap, .. } => is_even(gap),
        Part::Header(_) | Part::Changed { .. } => true,
    }
}

/// Whether a part shows the line or, as a fold that is not open, hides it.
#[logic(open(super))]
pub fn shows(part: Part, open: &BTreeSet<usize>, in_new: bool, line: Int) -> bool {
    pearlite! {
        match part {
            Part::Header(_) => false,
            Part::Unchanged(gap) => has_line(gap_side(gap, in_new), line),
            Part::Fold { block, gap } => if is_member(*open, &block) {
                line == gap_side(gap, in_new).start.0@
            } else {
                has_line(gap_side(gap, in_new), line)
            },
            Part::Changed { block, .. } => {
                has_line(if in_new { block.new } else { block.old }, line)
            }
        }
    }
}

#[logic(open(super))]
pub fn once_if(condition: bool) -> Int {
    if condition { 1 } else { 0 }
}

/// How many of the parts show or hide the line.
#[logic(open(super))]
#[variant(parts.len())]
pub fn times_shown(parts: Seq<Part>, open: &BTreeSet<usize>, in_new: bool, line: Int) -> Int {
    pearlite! {
        if parts.len() == 0 {
            0
        } else {
            times_shown(parts.subsequence(0, parts.len() - 1), open, in_new, line)
                + once_if(shows(parts[parts.len() - 1], open, in_new, line))
        }
    }
}

/// How many of the first `count` hunks have the line.
#[logic(open(super))]
#[variant(count)]
#[requires(0 <= count && count <= hunks.len())]
pub fn times_in_hunks(hunks: Seq<Hunk>, count: Int, in_new: bool, line: Int) -> Int {
    pearlite! {
        if count <= 0 {
            0
        } else {
            times_in_hunks(hunks, count - 1, in_new, line)
                + once_if(has_line(hunk_side(hunks[count - 1], in_new), line))
        }
    }
}

/// Whether each part has rows, and ends as many rows after the part before it. A row that a
/// [`u64`] cannot count is the last it can.
#[logic(open(super))]
pub fn ends_match(parts: Seq<Part>, ends: Seq<u64>) -> bool {
    pearlite! {
        parts.len() == ends.len() && sorted(ends)
            && forall<part: Int> 0 <= part && part < parts.len() ==> rows_of(parts[part]) > 0
                && ends[part]@ == least(start(ends, part) + rows_of(parts[part]), u64::MAX@)
    }
}

/// How many rows there are, or as many as an index can count.
#[logic(open(super))]
pub fn row_count(layout: Layout) -> Int {
    pearlite! { least(start(layout.ends@, layout.ends@.len()), usize::MAX@) }
}

/// Whether `line` is the one `offset` lines after the first, or [`None`] past the last.
#[logic(open(super))]
pub fn is_line_at(lines: LineRange, offset: Int, line: Option<Line>) -> bool {
    pearlite! {
        match line {
            Some(line) => offset < size(lines) && line.0@ == lines.start.0@ + offset,
            None => offset >= size(lines),
        }
    }
}

/// Whether `row` is the one `offset` rows after the first of `part`.
#[logic(open(super))]
pub fn is_row(row: Row, part: Part, offset: Int) -> bool {
    pearlite! {
        match (part, row) {
            (Part::Header(hunk), Row::Header(shown)) => shown == hunk,
            (Part::Unchanged(gap), Row::Unchanged { old, new }) => {
                old.0@ == gap.old.start.0@ + offset
                    && new.0@ == least(gap.new.start.0@ + offset, u32::MAX@)
            }
            (Part::Fold { block, gap }, Row::Fold { block: shown, old, new, lines }) => {
                shown == block && old == gap.old.start && new == gap.new.start
                    && lines@ == size(gap.old)
            }
            (Part::Changed { index, block }, Row::Changed { block: shown, old, new }) => {
                shown == index && is_line_at(block.old, offset, old)
                    && is_line_at(block.new, offset, new)
            }
            _ => false,
        }
    }
}

#[logic(open(super))]
pub fn is_sought(part: Part, sought: Sought) -> bool {
    match (part, sought) {
        (Part::Header(hunk), Sought::Hunk(wanted)) => hunk == wanted,
        (Part::Changed { index, .. }, Sought::Block(wanted)) => index == wanted,
        _ => false,
    }
}

/// Whether `row` is the first of the first part that is sought, or [`None`] if there is none or
/// its row is too far down for an index.
#[logic(open(super))]
pub fn is_first(layout: Layout, sought: Sought, row: Option<usize>) -> bool {
    pearlite! {
        match row {
            Some(row) => exists<part: Int> 0 <= part && part < layout.parts@.len()
                && is_sought(layout.parts@[part], sought) && row@ == start(layout.ends@, part)
                && forall<earlier: Int> 0 <= earlier && earlier < part
                    ==> !is_sought(layout.parts@[earlier], sought),
            None => forall<part: Int> 0 <= part && part < layout.parts@.len()
                && is_sought(layout.parts@[part], sought)
                ==> start(layout.ends@, part) > usize::MAX@,
        }
    }
}
