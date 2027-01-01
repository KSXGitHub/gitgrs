//! Checks the spelling of commit messages with the Hunspell dictionaries of the system. None
//! is built in.
//!
//! The library that reads them, `spellbook`, is named in one private module alone, so that another one
//! can take its place.
//!
//! Whatever reads a file blocks, and a broken dictionary may make its reader panic, so a
//! program with a window calls [`Places::installed`], [`Dictionary::load`] and
//! [`Dictionary::suggest`] from a `gitgrs_worker` job.

pub use dictionary::{Dictionary, UnusableDictionary};
pub use language::Language;
pub use places::{Installed, Places};
pub use words::words;

mod dictionary;
mod engine;
mod language;
mod places;
mod words;
