//! Fetching from, cloning and pushing to other repositories.
//!
//! Every function blocks until its [`Session`] is cancelled or the operation is
//! done, so a program with a window calls it from a `gitgrs_worker` job. None of
//! them needs `git` or `ssh`. The programs that one may start are the credential
//! helpers and the SSH command that the user configured, and the hooks, which a
//! [`HookRunner`] runs.

pub use clone::{CloneOptions, CloneReport, SubmoduleFailure, clone};
pub use credentials::{
    Credential, Credentials, HostDecision, HostKeyRequest, NoPrompt, PassphraseRequest,
    PasswordAnswer, PasswordRefusal, PasswordRequest, Prompt, Secret,
};
pub use environment::Environment;
pub use error::{RemoteError, RemoteResult};
pub use fetch::{
    FetchOptions, FetchRejection, FetchReport, RefUpdate, RefUpdateKind, TagPolicy, fetch,
};
pub use hook::{HookCall, HookOutcome, HookRunner};
pub use push::{
    PushAttempt, PushOptions, PushReport, PushSource, PushSpec, PushStatus, PushedRef, Rejection,
    push,
};
pub use session::Session;
pub use url::{RemoteUrl, target_directory_name};
pub use web::{HostedRepository, hosted_repository};

mod ancestry;
mod clone;
mod config;
mod credentials;
mod daemon;
mod environment;
mod error;
mod fetch;
mod hook;
mod http;
mod interruptible;
mod keep_file;
mod local;
mod objects;
mod pack;
mod packet;
mod push;
mod ref_names;
mod session;
mod socket;
mod ssh;
mod transfer_progress;
mod transport;
mod url;
mod web;
