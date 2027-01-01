use super::{Layout, Row, part::Sought};
use gitgrs_viewport::{block_at, start_of};

#[cfg(creusot)]
use super::logic::{is_first, is_row, is_sought, row_count};
#[cfg(creusot)]
use creusot_std::{
    logic::Int,
    macros::{ensures, invariant},
};
#[cfg(creusot)]
use gitgrs_viewport::logic::start;

impl Layout {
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
