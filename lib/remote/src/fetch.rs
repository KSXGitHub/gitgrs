pub(crate) use transfer::{Received, Transfer, Transferred};

use crate::{
    RemoteError, RemoteResult, RemoteUrl, Session,
    config::name_committer,
    transport::{ChosenBy, check_allowed},
    url::respell_remotes,
};
use derive_more::Display;
use gitgrs_git::{RefName, RemoteName, Repository};
use gix::{
    ObjectId, Remote,
    bstr::{BString, ByteSlice},
    refspec::{Instruction, RefSpec, instruction::Fetch},
    remote::{Direction, fetch::Tags},
};
use to_merge::ToMerge;

mod fetch_head;
mod obstacles;
mod prune;
mod to_merge;
mod transfer;
mod unreadable;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FetchOptions {
    pub tags: TagPolicy,
    /// Delete the remote-tracking branches whose branch is gone. This happens as
    /// well if `fetch.prune` or the remote's own `prune` says so.
    pub prune: bool,
}

/// Which tags to fetch along with the branches.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TagPolicy {
    /// What the remote's `tagOpt` says, or else the tags of the commits that are
    /// here after the fetch. Without a refspec that has a destination, those are
    /// left out.
    #[default]
    Automatic,
    None,
    All,
}

impl TagPolicy {
    fn for_remote(self, remote: &Remote<'_>) -> Tags {
        match self {
            Self::Automatic => match remote.fetch_tags() {
                Tags::Included if !has_destination(remote) => Tags::None,
                tags => tags,
            },
            Self::None => Tags::None,
            Self::All => Tags::All,
        }
    }
}

/// Whether a refspec of the remote says which ref to write here.
fn has_destination(remote: &Remote<'_>) -> bool {
    let refspecs = remote.refspecs(Direction::Fetch).iter();
    refspecs
        .map(RefSpec::to_ref)
        .map(|refspec| refspec.instruction())
        .any(|instruction| matches!(instruction, Instruction::Fetch(Fetch::AndUpdate { .. })))
}

/// What a fetch changed.
#[derive(Clone, Debug)]
pub struct FetchReport {
    pub remote_url: RemoteUrl,
    /// The refs that changed or could not be. A ref that was up to date is not
    /// listed.
    pub updates: Vec<RefUpdate>,
}

/// What happened to one ref of this repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefUpdate {
    pub name: RefName,
    /// What the ref pointed at, or nothing if it is new.
    pub old: Option<ObjectId>,
    /// What the remote has, or nothing if the ref is gone there.
    pub new: Option<ObjectId>,
    pub kind: RefUpdateKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RefUpdateKind {
    New,
    FastForward,
    /// The ref moved to a commit that does not contain the old one.
    Forced,
    Deleted,
    /// The ref stays at [`RefUpdate::old`].
    Rejected(FetchRejection),
}

/// Why a fetch does not write a ref.
#[derive(Clone, Debug, Display, Eq, PartialEq)]
pub enum FetchRejection {
    #[display("it would lose commits")]
    LosesCommits,
    #[display("it is checked out")]
    CheckedOut,
    #[display("the tag is another one here")]
    TagExists,
    #[display("the branch has no commit there")]
    Unborn,
    #[display("the remote did not send it")]
    NotSent,
    #[display("{_0} exists")]
    InTheWay(RefName),
}

/// How much memory the objects may take that a fetch reads more than once. For each branch
/// that is far behind, the same commits are read again.
const OBJECT_CACHE_BYTES: usize = 256 << 20;

/// Fetch what the refspecs of `remote` say, and update the refs that follow it.
pub fn fetch(
    repository: &Repository,
    remote: &RemoteName,
    options: FetchOptions,
    session: &Session,
) -> RemoteResult<FetchReport> {
    let session = &session.for_operation();
    session.check_cancelled()?;
    let mut local = repository.local();
    name_committer(&mut local)?;
    respell_remotes(&mut local)?;
    local.object_cache_size(OBJECT_CACHE_BYTES);
    let prune = options.prune || prunes_by_itself(&local, remote);
    let configured = find_remote(&local, remote)?;
    let tags = options.tags.for_remote(&configured);
    let url = url_of(&configured, remote)?;
    check_allowed(&local, &url, ChosenBy::User)?;
    let to_merge = ToMerge::of(&configured, remote);
    let transfer = Transfer {
        remote: configured.clone().with_fetch_tags(tags),
        url: url.clone(),
        reflog: format!("fetch: {remote}"),
        extra_refspecs: to_merge.extra_refspecs(&configured),
        prune,
        into_packed_refs: false,
    };
    let Received {
        ref_map,
        mut updates,
        missing_tags,
    } = transfer.run(session)?.in_this_format(&local)?;
    if !missing_tags.is_empty() {
        let transfer = Transfer {
            remote: only_tags(configured, &missing_tags)?,
            extra_refspecs: Vec::new(),
            ..transfer
        };
        let tags = transfer.run(session)?.in_this_format(&local)?;
        updates.extend(tags.updates);
    }
    fetch_head::write(&local, &url, &ref_map, &to_merge, &updates)?;
    Ok(FetchReport {
        remote_url: url,
        updates,
    })
}

/// The remote with the named tags as all that there is to fetch.
fn only_tags<'a>(mut remote: Remote<'a>, tags: &[BString]) -> RemoteResult<Remote<'a>> {
    let specs = tags.iter().map(|tag| {
        let mut spec = tag.clone();
        spec.push(b':');
        spec.extend_from_slice(tag);
        spec
    });
    remote.replace_refspecs(specs, Direction::Fetch)?;
    Ok(remote.with_fetch_tags(Tags::None))
}

pub(crate) fn find_remote<'a>(
    repository: &'a gix::Repository,
    name: &RemoteName,
) -> RemoteResult<Remote<'a>> {
    repository
        .try_find_remote(name.as_bstr())
        .filter(|_| is_configured(repository, name))
        .ok_or_else(|| RemoteError::UnknownRemote { name: name.clone() })?
        .map_err(|error| broken_url(repository, name).unwrap_or_else(|| error.into()))
}

/// What is wrong with a URL of a remote. The library would repeat the URL along
/// with the password in it.
fn broken_url(repository: &gix::Repository, name: &RemoteName) -> Option<RemoteError> {
    let config = repository.config_snapshot();
    ["url", "pushurl"]
        .iter()
        .filter_map(|key| config.plumbing().strings(&format!("remote.{name}.{key}")))
        .flatten()
        .find_map(|url| RemoteUrl::parse(url.as_slice()).err())
}

/// The library takes a name without a configuration for a path.
fn is_configured(repository: &gix::Repository, name: &RemoteName) -> bool {
    repository
        .remote_names()
        .iter()
        .any(|known| known.as_bstr() == name.as_bstr())
}

/// The address of a remote once `insteadOf` has been applied.
pub(crate) fn url_of(remote: &Remote<'_>, name: &RemoteName) -> RemoteResult<RemoteUrl> {
    remote
        .url(Direction::Fetch)
        .cloned()
        .map(RemoteUrl::from)
        .ok_or_else(|| RemoteError::UnknownRemote { name: name.clone() })
}

fn prunes_by_itself(repository: &gix::Repository, remote: &RemoteName) -> bool {
    let config = repository.config_snapshot();
    config
        .boolean(&format!("remote.{remote}.prune"))
        .or_else(|| config.boolean("fetch.prune"))
        .unwrap_or_default()
}
