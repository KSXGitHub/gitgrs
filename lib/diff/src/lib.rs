//! The difference of two texts, and the rows that show it.
//!
//! [`compare()`] finds the [`Block`]s of lines that changed. A [`Layout`] turns them into
//! rows, unified or side by side, without a copy of any line, so that the memory it
//! takes follows the number of changes rather than the length of the file. A
//! [`Selection`] of lines can be staged, unstaged or discarded.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use compare::{LineStat, Whitespace, compare};
pub use gitgrs_changed_part::changed_part;
pub use gitgrs_hunk::{Arrangement, Block, Folding, Hunk, Layout, Line, LineRange, Row};
pub use heading::HeadingRule;
pub use hunk::hunks;
pub use selection::{Selection, Version};
pub use text::{Ending, Text, TooLong};
pub use unified::write_hunks;

mod compare;
mod heading;
mod hunk;
mod selection;
mod text;
mod unified;
