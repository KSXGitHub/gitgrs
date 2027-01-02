use crate::{
    BlobId, BranchName, CommitId, GitError, GitResult, Message, RefKind, RefName, RemoteName,
    RemoteRef, Repository, Signature, TagObjectId, Tracking, TreeId, ancestry::divergence,
    commit::signature,
};
use bstr::{BStr, ByteSlice};
use gitgrs_worker::Cancel;
use gix::{ObjectId, object::Kind, refs::file::find::ReferenceDecode, remote::Direction};
use std::{collections::BTreeSet, os::unix::ffi::OsStrExt};

/// The refs of a repository at one moment.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RefSnapshot {
    pub head: Head,
    /// Every ref that leads to a commit, in the order of the names. `refs/stash` and the
    /// symbolic refs are left out.
    pub refs: Vec<Ref>,
    /// The other ones, in the order of the names.
    pub others: Vec<OtherRef>,
    pub stashes: Vec<Stash>,
    /// The configured remotes, in the order of the names.
    pub remotes: Vec<RemoteName>,
    pub tracking: Tracking,
    /// The commits that the history of a shallow clone ends with.
    pub boundary: BTreeSet<CommitId>,
}

/// What is checked out.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Head {
    Branch {
        name: BranchName,
        commit: CommitId,
    },
    Detached(CommitId),
    /// A branch without a commit yet, if its name is one git accepts.
    Unborn(Option<BranchName>),
    #[default]
    Unreadable,
}

impl Head {
    #[must_use]
    pub fn commit(&self) -> Option<CommitId> {
        match self {
            Self::Branch { commit, .. } | Self::Detached(commit) => Some(*commit),
            Self::Unborn(_) | Self::Unreadable => None,
        }
    }

    #[must_use]
    pub fn branch(&self) -> Option<&BranchName> {
        match self {
            Self::Branch { name, .. } => Some(name),
            Self::Unborn(name) => name.as_ref(),
            Self::Detached(_) | Self::Unreadable => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ref {
    pub name: RefName,
    /// The commit that it leads to, through a tag object if there is one.
    pub commit: CommitId,
    pub tag: Option<TagObjectId>,
    /// When its commit was committed, or its tag tagged, in seconds since 1970.
    pub last_activity: Option<i64>,
    /// The ref that a local branch follows, whether or not it exists.
    pub upstream: Option<RefName>,
    /// The ref of a remote that a local branch follows, whether or not it is fetched.
    pub follows: Option<RemoteRef>,
}

/// A ref that leads to no commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OtherRef {
    pub name: RefName,
    pub target: OtherTarget,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OtherTarget {
    File(BlobId),
    Directory(TreeId),
    /// Nothing that the ref could stand for, and why.
    Broken(String),
    /// What the file of the ref says is no id and no other ref. This is why.
    Damaged(String),
}

/// An entry of the stash, where 0 is the newest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stash {
    pub index: usize,
    pub commit: CommitId,
    pub message: String,
}

/// How far a branch and its upstream have moved apart.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Divergence {
    /// The commits that only the branch has.
    pub ahead: usize,
    /// The commits that only the upstream has.
    pub behind: usize,
}

/// An annotated tag.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tag {
    pub id: TagObjectId,
    pub tagger: Option<Signature>,
    pub message: Message,
}

impl RefSnapshot {
    /// The configured remote that the name of a ref such as `refs/remotes/origin/main` begins
    /// with, and the rest of the name. Of `team` and `team/one` it is the longer one.
    ///
    /// The remote itself may have another name for the ref, which [`Tracking`] knows.
    #[must_use]
    pub fn split_remote<'name>(&self, name: &'name RefName) -> Option<(&RemoteName, &'name BStr)> {
        if name.kind() != RefKind::RemoteBranch {
            return None;
        }
        let short = name.short();
        short.rfind_iter("/").find_map(|slash| {
            let (remote, rest) = (short.get(..slash)?, short.get(slash.checked_add(1)?..)?);
            let position = self
                .remotes
                .binary_search_by(|known| known.as_bstr().cmp(remote.as_bstr()));
            Some((self.remotes.get(position.ok()?)?, rest.as_bstr()))
        })
    }
}

impl Repository {
    /// What is checked out, without reading the other refs.
    #[must_use]
    pub fn head(&self) -> Head {
        read_head(&self.local())
    }

    pub fn refs(&self) -> GitResult<RefSnapshot> {
        let local = self.local();
        let (mut refs, mut others) = (Vec::new(), Vec::new());
        for reference in local.references()?.all()? {
            match reference.map(|reference| read_ref(&local, reference)) {
                Ok(Some(Ok(reference))) => refs.push(reference),
                Ok(Some(Err(other))) => others.push(other),
                Ok(None) => {}
                Err(error) => others.extend(damaged_ref(error)),
            }
        }
        refs.sort_by(|left, right| left.name.cmp(&right.name));
        others.sort_by(|left, right| left.name.cmp(&right.name));
        let remotes = local.remote_names();
        let remotes: Vec<_> = remotes
            .iter()
            .filter_map(|name| RemoteName::new(name.as_ref() as &[u8]).ok())
            .collect();
        let boundary = local.shallow_commits()?;
        let boundary = boundary.iter().flat_map(|commits| commits.iter());
        Ok(RefSnapshot {
            boundary: boundary.copied().map(CommitId::from).collect(),
            head: read_head(&local),
            refs,
            others,
            stashes: read_stashes(&local),
            tracking: Tracking::read(&local, &remotes),
            remotes,
        })
    }

    #[must_use]
    pub fn has_ref(&self, name: &RefName) -> bool {
        let local = self.local();
        let found = local.try_find_reference(name.as_bstr());
        found.is_ok_and(|found| found.is_some())
    }

    /// The branch that `refs/remotes/<remote>/HEAD` stands for.
    #[must_use]
    pub fn remote_head(&self, remote: &BStr) -> Option<RefName> {
        let local = self.local();
        let name = format!("refs/remotes/{remote}/HEAD");
        let head = local.try_find_reference(name.as_str()).ok()??;
        let target = head.target().try_name()?.to_owned();
        Some(target.into())
    }

    /// Compare a branch with its upstream. A long history takes a while.
    pub fn divergence(
        &self,
        branch: CommitId,
        upstream: CommitId,
        cancel: &Cancel,
    ) -> GitResult<Divergence> {
        if cancel.is_cancelled() {
            return Err(GitError::Cancelled);
        }
        divergence(&self.local(), branch, upstream)
    }

    pub fn tag(&self, id: TagObjectId) -> GitResult<Tag> {
        let local = self.local();
        let object = local.find_tag(id.object_id())?;
        let tag = object.decode()?;
        Ok(Tag {
            id,
            tagger: tag.tagger()?.map(|tagger| signature(Ok(tagger), None)),
            message: Message::read(tag.message, None),
        })
    }
}

/// Nothing for a ref that only stands for another ref.
fn read_ref(
    local: &gix::Repository,
    mut reference: gix::Reference<'_>,
) -> Option<Result<Ref, OtherRef>> {
    let name = RefName::from(reference.name().to_owned());
    let target = reference.try_id()?.detach();
    if name.kind() == RefKind::Stash {
        return None;
    }
    let is_branch = name.kind() == RefKind::Branch;
    let upstream = is_branch.then(|| read_upstream(&reference)).flatten();
    let follows = is_branch.then(|| read_remote_ref(&reference)).flatten();
    let Ok(commit) = reference.peel_to_commit() else {
        let target = other_target(local, target, name.kind());
        return Some(Err(OtherRef { name, target }));
    };
    let (tag, tagged) = match local.find_tag(target) {
        Ok(tag) => {
            let tagger = tag.tagger().ok().flatten();
            (
                Some(target.into()),
                tagger.map(|tagger| tagger.time()).and_then(Result::ok),
            )
        }
        Err(_) => (None, None),
    };
    let last_activity = tagged.or_else(|| commit.time().ok());
    Some(Ok(Ref {
        name,
        commit: commit.id.into(),
        tag,
        last_activity: last_activity.map(|time| time.seconds),
        upstream,
        follows,
    }))
}

/// A ref whose file could be read, but not understood. Nothing if the error is another one.
fn damaged_ref(error: gix::Error) -> Option<OtherRef> {
    let damaged = error.downcast_any_ref::<ReferenceDecode>()?;
    let path = damaged.relative_path.as_os_str().as_bytes();
    let name = RefName::new(path).ok()?;
    let reason = GitError::from(error).to_string();
    (name.kind() != RefKind::Stash).then_some(OtherRef {
        name,
        target: OtherTarget::Damaged(reason),
    })
}

/// What a ref leads to that leads to no commit.
fn other_target(local: &gix::Repository, target: ObjectId, kind: RefKind) -> OtherTarget {
    let object = local.find_object(target);
    let object = match object.and_then(gix::Object::peel_tags_to_end) {
        Ok(object) => object,
        Err(error) => return OtherTarget::Broken(GitError::from(error).to_string()),
    };
    let is_branch = matches!(kind, RefKind::Branch | RefKind::RemoteBranch);
    match object.kind {
        Kind::Blob if !is_branch => OtherTarget::File(object.id.into()),
        Kind::Tree if !is_branch => OtherTarget::Directory(object.id.into()),
        other => OtherTarget::Broken(format!("{} is a {other} and no commit", object.id)),
    }
}

/// What the configuration says that a branch follows, which may be another local branch.
fn read_upstream(branch: &gix::Reference<'_>) -> Option<RefName> {
    let remote = branch.remote_name(Direction::Fetch)?;
    let upstream = if remote.as_bstr() == "." {
        branch.remote_ref_name(Direction::Fetch)
    } else {
        branch.remote_tracking_ref_name(Direction::Fetch)
    };
    upstream.and_then(Result::ok).map(RefName::from)
}

/// What the configuration says that a branch follows on a remote.
fn read_remote_ref(branch: &gix::Reference<'_>) -> Option<RemoteRef> {
    let remote = branch.remote_name(Direction::Fetch)?;
    let name = branch.remote_ref_name(Direction::Fetch)?.ok()?;
    Some(RemoteRef {
        remote: RemoteName::new(remote.as_bstr()).ok()?,
        name: name.into(),
    })
}

fn read_head(local: &gix::Repository) -> Head {
    let Ok(head) = local.head() else {
        return Head::Unreadable;
    };
    let branch = head
        .referent_name()
        .map(ToOwned::to_owned)
        .map(RefName::from)
        .and_then(|name| name.branch());
    if head.is_unborn() {
        return Head::Unborn(branch);
    }
    match (branch, head.into_peeled_id()) {
        (_, Err(_)) => Head::Unreadable,
        (Some(name), Ok(commit)) => Head::Branch {
            name,
            commit: commit.detach().into(),
        },
        (None, Ok(commit)) => Head::Detached(commit.detach().into()),
    }
}

fn read_stashes(local: &gix::Repository) -> Vec<Stash> {
    let Ok(Some(stash)) = local.try_find_reference("refs/stash") else {
        return Vec::new();
    };
    let mut log = stash.log_iter();
    let Ok(Some(lines)) = log.rev() else {
        return Vec::new();
    };
    let entries = lines.filter_map(Result::ok).enumerate();
    entries
        .map(|(index, line)| Stash {
            index,
            commit: line.new_oid.into(),
            message: line.message.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests;
