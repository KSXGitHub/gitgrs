//! What the window shows.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use app::{App, Start};
pub use env::{WindowCommand, WindowInfo};
pub use workspace::StartSelection;

mod action;
mod app;
mod avatar;
mod credentials;
mod date;
mod dialog;
mod diff;
mod env;
mod external;
mod files;
mod header;
mod history;
mod icon;
mod list;
mod notice;
mod operation;
mod repository;
mod scroll;
mod split;
mod syntax;
mod text;
mod theme;
mod widget;
mod workspace;

#[cfg(test)]
mod testing;
