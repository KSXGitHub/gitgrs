use super::Row;
use crate::{Block, LineRange};

#[cfg(creusot)]
use super::logic::{is_cut, is_cut_twice, is_even, is_row, is_sought, rows_of};
#[cfg(creusot)]
use crate::logic::{least, size};
#[cfg(creusot)]
use creusot_std::macros::{ensures, requires};

/// Rows that are alike.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub(super) enum Part {
    Header(usize),
    Unchanged(Gap),
    Changed { index: usize, block: Block },
    Fold { block: usize, gap: Gap },
}

/// The unchanged lines between two blocks.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub(super) struct Gap {
    pub(super) old: LineRange,
    pub(super) new: LineRange,
}

/// A gap in three, of which the lines in the middle can be hidden.
#[derive(Clone, Copy)]
pub(super) struct Folded {
    pub(super) before: Gap,
    pub(super) hidden: Gap,
    pub(super) after: Gap,
}

/// What to look for among the parts.
#[derive(Clone, Copy)]
pub(super) enum Sought {
    Hunk(usize),
    Block(usize),
}

impl Gap {
    #[cfg_attr(creusot, ensures(is_even(self) ==> is_cut(self, result.0, result.1)))]
    #[cfg_attr(creusot, ensures(size(result.0.old) == least(length@, size(self.old))
        && size(result.0.old) + size(result.1.old) == size(self.old)))]
    pub(super) fn cut(self, length: u32) -> (Self, Self) {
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
    pub(super) fn fold(self, kept: (u32, u32)) -> Option<Folded> {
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
    pub(super) fn rows(self) -> u32 {
        match self {
            Self::Header(_) | Self::Fold { .. } => 1,
            Self::Unchanged(gap) => gap.old.len(),
            Self::Changed { block, .. } => block.old.len().max(block.new.len()),
        }
    }

    #[cfg_attr(creusot, requires(offset@ < rows_of(self)))]
    #[cfg_attr(creusot, ensures(is_row(result, self, offset@)))]
    pub(super) fn row(self, offset: u32) -> Row {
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
    pub(super) fn is(self, sought: Sought) -> bool {
        match (self, sought) {
            (Self::Header(hunk), Sought::Hunk(wanted)) => hunk == wanted,
            (Self::Changed { index, .. }, Sought::Block(wanted)) => index == wanted,
            _ => false,
        }
    }
}
