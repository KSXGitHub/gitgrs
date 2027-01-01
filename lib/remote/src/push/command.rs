use gitgrs_git::RefName;
use gix::{ObjectId, hash::Kind};

/// What to do to one ref of the remote. Nothing stands for a ref that does not
/// exist.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Command {
    pub name: RefName,
    pub old: Option<ObjectId>,
    pub new: Option<ObjectId>,
}

impl Command {
    /// What the protocol writes for [`Self::old`], which is all zeros for nothing.
    pub(crate) fn old_id(&self, hash: Kind) -> ObjectId {
        self.old.unwrap_or_else(|| hash.null())
    }

    /// What the protocol writes for [`Self::new`], which is all zeros for nothing.
    pub(crate) fn new_id(&self, hash: Kind) -> ObjectId {
        self.new.unwrap_or_else(|| hash.null())
    }
}
