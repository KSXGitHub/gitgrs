//! What gitgrs asks of the operating system, one trait for each capability.
//!
//! A function that needs some of them takes one type parameter, `Sys`, and names them in its
//! bounds. The program passes [`Host`]. A test passes a type of its own, so that it can have
//! a disk that is full or a home directory that is not known.

pub use file_system::{
    FsCanonicalize, FsCopy, FsCreate, FsCreateDirAll, FsLock, FsReadToString, FsRemoveFile,
    FsRename, FsSyncAll,
};
pub use process::{EnvVar, HomeDir};

mod delegate;
mod file_system;
mod process;

/// This computer.
#[derive(Clone, Copy, Debug)]
pub struct Host;
