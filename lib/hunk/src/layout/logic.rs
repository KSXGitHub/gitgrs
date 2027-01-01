//! What the contracts of a [`Layout`] are stated in.

use super::{
    Arrangement, Folding, Layout, Row,
    order::is_in_order,
    part::{Gap, Part, Sought},
};
use crate::{
    Block, Hunk, Line, LineRange,
    logic::{has_line, least, size},
};
use creusot_std::{
    logic::{Int, Seq},
    macros::{logic, requires, variant},
};
use gitgrs_viewport::logic::{sorted, start};
use std::collections::BTreeSet;

/// Whether `value` is in `set`.
#[logic(opaque)]
pub fn is_member(_set: BTreeSet<usize>, _value: &usize) -> bool {
    dead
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

/// Whether `gap` does not start above its hunk.
#[logic(open(super))]
pub fn is_reached(hunk: Hunk, gap: Gap) -> bool {
    pearlite! {
        hunk.old.start.0@ <= gap.old.start.0@ && hunk.new.start.0@ <= gap.new.start.0@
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
            && (forall<left: Int, right: Int>
                hunk.blocks.start@ <= left && left < right && right < hunk.blocks.end@
                    ==> blocks[left].old.end.0@ <= blocks[right].old.start.0@
                        && blocks[left].new.end.0@ <= blocks[right].new.start.0@)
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

/// Whether a part has as many unchanged lines in both texts, and some if it is a fold.
#[logic(open(super))]
pub fn is_balanced(part: Part) -> bool {
    match part {
        Part::Unchanged(gap) => is_even(gap),
        Part::Fold { gap, .. } => is_even(gap) && size(gap.old) > 0,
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

/// The line of one text that a row shows. A fold shows the first that it hides.
#[logic(open(super))]
pub fn line_in(row: Row, in_new: bool) -> Option<Line> {
    match row {
        Row::Header(_) => None,
        Row::Unchanged { old, new } | Row::Fold { old, new, .. } => {
            Some(if in_new { new } else { old })
        }
        Row::Changed { old, new, .. } => {
            if in_new {
                new
            } else {
                old
            }
        }
    }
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

#[logic(open(super))]
pub fn pushed(parts: Seq<Part>, part: Part) -> Seq<Part> {
    if rows_of(part) > 0 {
        parts.snoc(part)
    } else {
        parts
    }
}

/// Whether `after` starts with all of `before`.
#[logic(open(super))]
pub fn is_longer(before: Seq<Part>, after: Seq<Part>) -> bool {
    pearlite! {
        before.len() <= after.len()
            && forall<part: Int> 0 <= part && part < before.len() ==> after[part] == before[part]
    }
}

/// Whether `after` is `before` with every line of `gap` once more, in order.
#[logic(open(super))]
pub fn adds_gap(before: Seq<Part>, after: Seq<Part>, open: &BTreeSet<usize>, gap: Gap) -> bool {
    pearlite! {
        is_even(gap) ==> (forall<in_new: bool, line: Int>
            times_shown(after, open, in_new, line) == times_shown(before, open, in_new, line)
                + once_if(has_line(gap_side(gap, in_new), line)))
            && (forall<block: Int>
                is_in_order(before, open, (gap.old.start.0@, gap.new.start.0@, block))
                    ==> is_in_order(after, open, (gap.old.end.0@, gap.new.end.0@, block)))
    }
}

/// Whether `hidden` is `gap` without the lines that stay on either side.
#[logic(open(super))]
pub fn is_hidden_from(hidden: Gap, gap: Gap, kept: (u32, u32), folding: Option<Folding>) -> bool {
    pearlite! {
        match folding {
            Some(Folding { context, .. }) => {
                let above = least(kept.0@, context@);
                let below = least(kept.1@, context@);
                is_even(hidden) && size(hidden.old) >= 2
                    && hidden.old.start.0@ == gap.old.start.0@ + above
                    && hidden.new.start.0@ == gap.new.start.0@ + above
                    && hidden.old.end.0@ == gap.old.end.0@ - below
                    && hidden.new.end.0@ == gap.new.end.0@ - below
            }
            None => false,
        }
    }
}

/// Whether `lines` are what one part shows of a block: all of it side by side, and else the
/// removed lines or the added ones.
#[logic(open(super))]
pub fn is_arranged(lines: Block, block: Block, arrangement: Arrangement) -> bool {
    pearlite! {
        match arrangement {
            Arrangement::Split => lines == block,
            Arrangement::Unified => lines.old == block.old && size(lines.new) == 0
                || lines.new == block.new && size(lines.old) == 0,
        }
    }
}

/// Whether the lines of `gap` are in `hunk` with at least `context` lines between them and each
/// of its blocks.
#[logic(open(super))]
pub fn keeps_context(gap: Gap, hunk: Hunk, blocks: Seq<Block>, context: Int) -> bool {
    pearlite! {
        hunk.old.start.0@ <= gap.old.start.0@ && gap.old.end.0@ <= hunk.old.end.0@
            && hunk.new.start.0@ <= gap.new.start.0@ && gap.new.end.0@ <= hunk.new.end.0@
            && forall<index: Int> hunk.blocks.start@ <= index && index < hunk.blocks.end@
                ==> blocks[index].old.end.0@ + context <= gap.old.start.0@
                        && blocks[index].new.end.0@ + context <= gap.new.start.0@
                    || gap.old.end.0@ + context <= blocks[index].old.start.0@
                        && gap.new.end.0@ + context <= blocks[index].new.start.0@
    }
}

/// Whether `folding` may hide `gap`.
#[logic(open(super))]
pub fn leaves_context(gap: Gap, hunk: Hunk, blocks: Seq<Block>, folding: Option<Folding>) -> bool {
    pearlite! {
        match folding {
            Some(folding) => keeps_context(gap, hunk, blocks, folding.context@),
            None => false,
        }
    }
}

/// Whether `part` can show some of `hunk`: a block as it is arranged, and a fold only where it
/// leaves the context of every block.
#[logic(open(super))]
pub fn is_placed(
    part: Part,
    hunk: Hunk,
    blocks: Seq<Block>,
    (arrangement, folding): (Arrangement, Option<Folding>),
) -> bool {
    pearlite! {
        is_balanced(part) && match part {
            Part::Header(_) | Part::Unchanged(_) => true,
            Part::Changed { index, block } => hunk.blocks.start@ <= index@
                && index@ < hunk.blocks.end@ && is_arranged(block, blocks[index@], arrangement),
            Part::Fold { gap, .. } => leaves_context(gap, hunk, blocks, folding),
        }
    }
}

/// Whether every part but a header is placed in one of the hunks.
#[logic(open(super))]
pub fn are_placed(
    parts: Seq<Part>,
    hunks: Seq<Hunk>,
    blocks: Seq<Block>,
    look: (Arrangement, Option<Folding>),
) -> bool {
    pearlite! {
        forall<part: Int> 0 <= part && part < parts.len() ==> match parts[part] {
            Part::Header(_) => true,
            _ => exists<hunk: Int> 0 <= hunk && hunk < hunks.len()
                && is_placed(parts[part], hunks[hunk], blocks, look),
        }
    }
}
