//! Reading a git repository.
//!
//! Nothing here writes to one, but for [`mend_symbolic_ref`]. Every function blocks, so a program
//! with a window calls it from a `gitgrs_worker` job.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use ancestry::{Commits, Ends, merge_bases, merged_tree};
pub use commit::{Commit, CommitReader, Message, find_commit};
pub use config::ConfigGroup;
pub use content::{Content, ContentReader, HeadingSource, looks_binary};
pub use contribution::{Contribution, ContributionSearch};
pub use encoding::TextEncoding;
pub use error::{GitError, GitResult};
pub use file::{ChangeKind, FileChange, FileMode, FileVersion, Source};
pub use format::{UnsupportedFormat, check_format};
pub use id::{AbbreviatedId, BlobId, CommitId, TagObjectId, TreeId};
pub use name::{BranchName, InvalidName, RefKind, RefName, RemoteName, RepoPath, TagName};
pub use path_filter::{PathFilter, PathMatcher};
pub use person::{
    Identity, MissingIdentity, MissingPart, Role, Signature, Timestamp, clean_identities,
};
pub use range::{Range, RangeKind, WalkEnds};
pub use reference::{Divergence, Head, OtherRef, OtherTarget, Ref, RefSnapshot, Stash, Tag};
pub use regular_file::open_regular_file;
pub use repository::{Location, Repository};
pub use scan::{looks_like_repository, scan_for_repositories};
pub use status::{Conflict, Status};
pub use submodule::Submodule;
pub use symbolic::{mend_symbolic_ref, pointer_to};
pub use tracking::{RemoteRef, Tracking, UnknownOrigin};
pub use trailer::{TrailerPerson, trailer_people};
pub use tree::TreeEntry;
pub use walk::{CommitSummary, WalkEvent, WalkOrder, WalkRequest};

mod ancestry;
mod commit;
mod config;
mod content;
mod contribution;
mod encoding;
mod error;
mod file;
mod format;
mod id;
mod name;
mod path_filter;
mod person;
mod range;
mod reference;
mod regular_file;
mod repository;
mod scan;
mod status;
mod submodule;
mod symbolic;
mod tracking;
mod trailer;
mod tree;
mod walk;
