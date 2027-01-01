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

pub use compare::{Block, LineStat, Whitespace, compare};
pub use hunk::{Hunk, hunks};
pub use layout::{Arrangement, Folding, Layout, Row};
pub use line::{Line, LineRange};
pub use selection::{Selection, Version};
pub use text::{Ending, Text, TooLong};
pub use unified::write_hunks;
pub use word::changed_part;

mod compare;
mod hunk;
mod layout;
mod line;
mod selection;
mod text;
mod unified;
mod word;
