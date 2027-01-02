//! Every operation that changes a local repository.
//!
//! None of them uses the network. Every function blocks, so a program with a
//! window calls it from a `gitgrs_worker` job. None asks a question either: an
//! operation that needs a decision describes it in its result, and the caller
//! makes another call with the answer.

pub use abort::abort;
pub use branch::{
    MergeState, create_branch, delete_branch, follow_remote_ref, merge_state, rename_branch,
    set_upstream, unset_upstream,
};
pub use branch_use::BranchUse;
pub use checkout::{CheckoutTarget, checkout};
pub use commit::{
    CommitRequest, Committed, InitialMessage, Position, TemplateFailure, commit, initial_message,
    staged_tree,
};
pub use commit_object::Signing;
pub use config::{ConfigFile, UserConfig, empty_config_value, set_config_value, set_config_values};
pub use conflict::{Conflicts, checkout_conflicts};
pub use discard::{delete_untracked, discard};
pub use error::{
    ChangeError, ChangeResult, Collision, Collisions, LocalChange, Unfinished, Unrestored,
};
pub use hook::{HookCall, HookFailure, HookName, HookOutcome, run_hook};
pub use merge::{FastForward, MergeOutcome, MergeSource, merge};
pub use message::tidy_message;
pub use partial::{
    content_id, to_index_content, to_worktree_content, write_index_content, write_worktree_content,
};
pub use pick::{PickOutcome, cherry_pick, revert};
pub use place::Destination;
pub use remote::{add_remote, forget_remote_branch, remove_remote, rename_remote, set_remote_url};
pub use reset::{ResetMode, reset};
pub use staging::{record_submodule, stage, unstage};
pub use stash::{StashOutcome, apply_stash, drop_stash, pop_stash, save_stash};
pub use tag::{create_tag, delete_tag, rename_tag};
pub use unfinished::{is_in_series, unfinished};

mod abort;
mod branch;
mod branch_use;
mod checkout;
mod commit;
mod commit_object;
mod config;
mod conflict;
mod content;
mod discard;
mod error;
mod filters;
mod head;
mod hook;
mod index;
mod inspect;
mod merge;
mod message;
mod partial;
mod pick;
mod place;
mod reflog;
mod refs;
mod remote;
mod rename;
mod reset;
mod sparse;
mod staging;
mod stash;
mod tag;
mod three_way;
mod transition;
mod tree;
mod unfinished;
mod worktree;

#[cfg(test)]
mod shallow_tests;
#[cfg(test)]
mod testing;
