//! A window on an X server of its own.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

mod clipboard;
mod desktop;
mod ime;
mod input;
mod lifecycle;
mod observer;
mod pointers;
mod presentation;
mod probe;
mod wayland;
