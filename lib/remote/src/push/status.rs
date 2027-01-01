use crate::{RemoteResult, RemoteUrl};
use derive_more::Display;
use gitgrs_git::RefName;
use gix::{ObjectId, bstr::BString};

/// A push to one of the URLs of a remote.
#[derive(Debug)]
pub struct PushAttempt {
    pub remote_url: RemoteUrl,
    pub outcome: RemoteResult<PushReport>,
}

/// What a push changed in one repository.
#[derive(Clone, Debug)]
pub struct PushReport {
    /// One for each [`PushSpec`](crate::PushSpec), in the same order.
    pub refs: Vec<PushedRef>,
    /// What the server and its hooks wrote, as it was sent, and then a line for each
    /// remote-tracking ref that could not be moved. It may hold escape sequences for
    /// colours, and carriage returns between states of progress.
    pub messages: BString,
}

impl PushReport {
    /// The refs that stay as they were although they should not.
    pub fn rejected(&self) -> impl Iterator<Item = (&PushedRef, &Rejection)> {
        self.refs.iter().filter_map(|pushed| match &pushed.status {
            PushStatus::Rejected(rejection) => Some((pushed, rejection)),
            PushStatus::Updated | PushStatus::UpToDate => None,
        })
    }
}

/// What happened to one ref of the remote.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PushedRef {
    pub name: RefName,
    /// What the ref pointed at before, or nothing if there was none.
    pub old: Option<ObjectId>,
    /// What the ref was to point at, or nothing if it was to be deleted.
    pub new: Option<ObjectId>,
    pub status: PushStatus,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PushStatus {
    Updated,
    UpToDate,
    Rejected(Rejection),
}

/// Why a ref of the remote was not updated.
#[derive(Clone, Debug, Display, Eq, PartialEq)]
pub enum Rejection {
    #[display("the remote has commits that this branch lacks. Integrate them first")]
    NonFastForward,
    #[display("the remote has commits that were not fetched yet. Fetch them first")]
    FetchFirst,
    #[display("the remote has a tag of this name that points at something else")]
    TagExists,
    #[display("the ref points at something that is not a commit, so moving it has to be forced")]
    NotACommit,
    #[display("the ref has changed on the remote since it was last seen")]
    Stale,
    #[display("the remote has no such ref")]
    NotFound,
    #[display("the server does not delete refs")]
    CannotDelete,
    #[display("another ref of this atomic push was rejected")]
    Atomic,
    /// The server refused, and this is the reason that it gave.
    #[display("the server refused: {_0}")]
    Remote(String),
}
