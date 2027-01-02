use crate::ref_names::Obstacle;
use derive_more::{Display, Error};
use gitgrs_git::{GitError, RefName, RemoteName};
use std::{io, path::PathBuf};

/// Why talking to another repository failed.
#[derive(Debug, Display, Error)]
#[non_exhaustive]
pub enum RemoteError {
    #[display("cancelled")]
    Cancelled,
    #[display("there is no remote named “{name}”")]
    UnknownRemote {
        name: RemoteName,
    },
    #[display("“{url}” is not the URL of a repository: {reason}")]
    InvalidUrl {
        url: String,
        reason: String,
    },
    #[display(
        "“{address}” cannot be read. On a server such as GitLab, “{from_root}” is the same, \
         and on any other “{from_home}”"
    )]
    RelativeAddress {
        address: String,
        from_root: String,
        from_home: String,
    },
    #[display("cannot connect to “{url}”: “{scheme}” URLs are not supported")]
    UnsupportedScheme {
        url: String,
        scheme: String,
    },
    #[display("the configuration does not allow “{scheme}” URLs, such as “{url}”")]
    ForbiddenScheme {
        url: String,
        scheme: String,
    },
    #[display("cannot find the host “{host}”. Check the URL and the network connection")]
    HostNotFound {
        host: String,
    },
    #[display("{address} refused the connection")]
    ConnectionRefused {
        address: String,
    },
    #[display("cannot connect to {address}: {source}")]
    Connection {
        address: String,
        source: io::Error,
    },
    #[display("{address} stopped answering")]
    TimedOut {
        address: String,
    },
    #[display("the certificate of {host} cannot be trusted: {reason}")]
    Certificate {
        host: String,
        reason: String,
    },
    #[display("{url} needs a password, and none was given")]
    AuthenticationCancelled {
        url: String,
    },
    #[display("{url} refused the credentials")]
    AuthenticationFailed {
        url: String,
    },
    #[display("{url} does not allow this account to access the repository")]
    AccessDenied {
        url: String,
    },
    #[display(
        "the key of {host} has changed, so this may be another server. If the change is \
         expected, remove line {line} of {}",
        file.display()
    )]
    HostKeyChanged {
        host: String,
        file: PathBuf,
        line: usize,
    },
    #[display("the key of {host} is marked as revoked on line {line} of {}", file.display())]
    HostKeyRevoked {
        host: String,
        file: PathBuf,
        line: usize,
    },
    #[display("the key of {host} is not trusted")]
    HostKeyRefused {
        host: String,
    },
    #[display(
        "{host} accepts none of the SSH keys. Register one of them there, or name another one \
         in ~/.ssh/config"
    )]
    NoAcceptedKey {
        host: String,
    },
    #[display(
        "{0} is encrypted in a way that gitgrs does not know. To change that, run \
         ssh-keygen -p -f {0}",
        file.display()
    )]
    UnsupportedKey {
        file: PathBuf,
    },
    #[display(
        "git can fetch here, and gitgrs cannot, because commit {commit} does not say in the \
         usual form who made it, or when. {remedy}"
    )]
    UnreadableCommit {
        commit: gix::ObjectId,
        remedy: &'static str,
    },
    #[display("there is no repository at {url}")]
    RepositoryNotFound {
        url: String,
    },
    #[display("{url} answered with the HTTP status {status}")]
    HttpStatus {
        url: String,
        status: u16,
    },
    #[display("{url} redirects to {target}, which is not followed: {reason}")]
    Redirect {
        url: String,
        target: String,
        reason: &'static str,
    },
    /// What the server wrote, which may span lines.
    #[display("the server reported: {message}")]
    #[error(ignore)]
    Server {
        message: String,
    },
    /// The `pre-push` hook refused, and this is what it wrote.
    #[display("the pre-push hook refused the push: {output}")]
    #[error(ignore)]
    HookRefused {
        output: String,
    },
    #[display("cannot run the {hook} hook: {source}")]
    Hook {
        hook: &'static str,
        source: io::Error,
    },
    #[display("the server closed the connection unexpectedly")]
    ConnectionClosed,
    #[display("the server broke the protocol: {reason}")]
    Protocol {
        reason: String,
    },
    #[display("SSH: {reason}")]
    Ssh {
        reason: String,
    },
    #[display("{}: {source}", path.display())]
    File {
        path: PathBuf,
        source: io::Error,
    },
    #[display("{} already exists and is not an empty directory", path.display())]
    DestinationNotEmpty {
        path: PathBuf,
    },
    #[display(
        "{} belongs to another user. To push to it, add it to safe.directory in your git \
         configuration",
        path.display()
    )]
    ForeignRepository {
        path: PathBuf,
    },
    #[display("no submodule can be at “{}”", path.display())]
    ForbiddenSubmodulePath {
        path: PathBuf,
    },
    #[display("{wanted} cannot exist next to {existing}")]
    RefInTheWay {
        wanted: RefName,
        existing: RefName,
    },
    Repository(#[error(source)] GitError),
}

pub type RemoteResult<Value> = Result<Value, RemoteError>;

impl From<GitError> for RemoteError {
    fn from(error: GitError) -> Self {
        match error {
            GitError::Cancelled => Self::Cancelled,
            error => Self::Repository(error),
        }
    }
}

impl From<Obstacle> for RemoteError {
    fn from(Obstacle { wanted, existing }: Obstacle) -> Self {
        Self::RefInTheWay { wanted, existing }
    }
}

impl From<gix::Error> for RemoteError {
    fn from(error: gix::Error) -> Self {
        Self::Repository(error.into())
    }
}
