//! Operations against real servers, with the `git` command as the judge.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test fails by panicking"
)]

mod clone;
mod daemon;
mod escaped_url;
mod fetch;
mod full_disk;
mod http;
mod isolation;
mod push;
mod replacement;
mod ssh;
mod submodule;
mod support;
mod transfer;
mod unconfigured;
mod wrong_port;
