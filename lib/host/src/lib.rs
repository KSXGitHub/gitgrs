//! What gitgrs asks of the operating system, one trait for each capability.
//!
//! A function that needs some of them takes one type parameter, `Sys`, and names them in its
//! bounds. The program passes [`Host`]. A test passes a type of its own, so that it can have
//! a disk that is full or a home directory that is not known.

pub use clock::Clock;
pub use file_system::{
    FsCanonicalize, FsCopy, FsCreate, FsCreateDir, FsCreateDirAll, FsLock, FsOpen, FsReadToString,
    FsRemoveDir, FsRemoveFile, FsRename, FsSymlink, FsSyncAll,
};
pub use process::{EnvVar, HomeDir};
pub use stream::IoCopy;

mod clock;
mod delegate;
mod file_system;
mod process;
mod stream;

/// This computer.
#[derive(Clone, Copy, Debug)]
pub struct Host;
