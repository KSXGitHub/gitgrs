//! Colours for the syntax of a file.
//!
//! [`highlight()`] runs on a worker and sends the colours of a few lines at a time, so that
//! the text can be shown before its colours are known.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use highlight::{Line, Source, Span, highlight};
pub use scheme::{Colour, Scheme};

mod highlight;
mod language;
mod languages;
mod scheme;
mod syntax;

/// Who wrote the syntaxes and the colour schemes, and under which licences, in markdown.
#[must_use]
pub fn acknowledgements() -> String {
    two_face::acknowledgement::listing().to_md()
}
