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

mod about;
mod accounts;
mod action;
mod app;
mod author;
mod avatar;
mod bidi;
mod commit;
mod credentials;
mod custom;
mod date;
mod dialog;
mod diff;
mod directory;
mod disk;
mod env;
mod external;
mod files;
mod header;
mod history;
mod icon;
mod keyboard;
mod list;
mod mail;
mod notice;
mod operation;
mod output;
mod patch;
mod picture;
mod preferences;
mod projects;
mod repository;
mod scroll;
mod shortcuts;
mod split;
mod syntax;
mod text;
mod text_font;
mod theme;
mod user;
mod widget;
mod workspace;

#[cfg(test)]
mod testing;
