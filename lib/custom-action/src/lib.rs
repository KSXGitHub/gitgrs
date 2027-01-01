//! The commands that the user has added to the menus, which the configuration of git holds
//! under `gitg.actions`.
//!
//! A command is split into words before the name of a branch or anything else from a
//! repository is put in, so that no value becomes a word or a command of its own.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use accelerator::Accelerator;
pub use action::{
    Check, CustomAction, InputHistory, InputPrompt, Level, MenuItem, QuestionPrompt, Report,
};
pub use error::ActionError;
pub use read::{CustomActions, Scope};
pub use run::Finished;
pub use template::{Template, UnbalancedQuotes};
pub use values::Values;

mod accelerator;
mod action;
mod error;
mod read;
mod run;
mod script;
mod take;
mod template;
mod values;
