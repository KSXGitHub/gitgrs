//! What gitgrs remembers between two runs: the preferences, the state of the windows, the
//! projects that were opened and the messages that were written.
//!
//! Each of them is a [`Stored`] value, which is a TOML file that several processes may
//! change at the same time.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use bounded::Bounded;
pub use directories::{UnknownHome, cache_directory, data_home};
pub use files::Files;
pub use inputs::{Inputs, latest_inputs};
pub use messages::{MessageLimits, Messages};
pub use preferences::{
    Activity, Column, CommitPreferences, DefaultSelection, DiffPreferences, DiffText,
    GeneralPreferences, HistoryPreferences, InterfacePreferences, Margin, Orientation, Preferences,
    RefOrder, StagingPreferences, TabWidth, TextDiffMode, ThemeChoice,
};
pub use projects::{Project, Projects};
pub use state::{CommitState, WindowState};
pub use stored::{StoreError, Stored};
pub use stored_path::StoredPath;
pub use words::PersonalWords;

mod bookmarks;
mod bounded;
mod directories;
mod files;
mod inputs;
mod messages;
mod preferences;
mod projects;
mod state;
mod stored;
mod stored_path;
mod words;
