//! The list of commits.
//!
//! [`load()`] runs on a worker and sends the list in [`Chunk`]s that never change again. The
//! frame loop keeps them in a [`History`], whose every question about a row is answered
//! without going through the rows before it, so that a million commits scroll like ten.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use chunk::{Chunk, GraphRow};
pub use filter::{CommitFilter, PersonPattern};
pub use load::{HistoryEvent, HistoryRequest, load};
pub use search::{Matches, SearchQuery, search};
pub use timeline::{CommitRow, History};

mod chunk;
mod filter;
mod load;
mod search;
mod timeline;
