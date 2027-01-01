//! Reading a git repository.
//!
//! Nothing here writes to one. Every function blocks, so a program with a window
//! calls it from a `gitgrs_worker` job.

pub use error::{GitError, GitResult};
pub use id::{AbbreviatedId, BlobId, CommitId, TagObjectId, TreeId};
pub use name::{BranchName, InvalidName, RefKind, RefName, RemoteName, RepoPath, TagName};
pub use person::{Identity, MissingIdentity, Role, Signature, Timestamp};
pub use repository::{Location, Repository};

mod error;
mod id;
mod name;
mod person;
mod repository;
