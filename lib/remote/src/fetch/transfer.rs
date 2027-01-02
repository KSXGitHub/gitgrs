use super::{FetchRejection, RefUpdate, RefUpdateKind, obstacles::Obstacles, prune, unreadable};
use crate::{
    RemoteError, RemoteResult, RemoteUrl, Session,
    ancestry::{Ancestry, commit_graph},
    keep_file::{KeepFile, KeepFiles},
    transfer_progress::TransferProgress,
    transport::{Link, Purpose, connect},
};
use gitgrs_git::RefName;
use gix::{
    ObjectId, Remote,
    bstr::{BString, ByteSlice},
    hash::Kind,
    object::Kind as ObjectKind,
    protocol::handshake::Ref,
    refs::{Target, transaction::PreviousValue},
    refspec::RefSpec,
    remote::{
        fetch::{
            RefLogMessage, RefMap, Status, Tags,
            refmap::{Source, SpecIndex},
            refs::update::{Mode, Outcome},
        },
        ref_map,
    },
};
use std::collections::BTreeMap;

/// One fetch, as an operation prepared it.
pub(crate) struct Transfer<'a> {
    pub remote: Remote<'a>,
    /// Where to connect to, which may differ from what the remote says.
    pub url: RemoteUrl,
    pub reflog: String,
    /// What to fetch besides the refspecs of the remote.
    pub extra_refspecs: Vec<RefSpec>,
    pub prune: bool,
    /// Whether the refs go into one file, which is quicker for a new repository.
    pub into_packed_refs: bool,
}

/// What a fetch did.
pub(crate) struct Received {
    pub ref_map: RefMap,
    pub updates: Vec<RefUpdate>,
    /// The annotated tags that the remote did not send along, because what they
    /// point at was here before.
    pub missing_tags: Vec<BString>,
}

/// How far a fetch got.
pub(crate) enum Transferred {
    Done(Received),
    /// The remote has object ids of another kind, and nothing was fetched.
    OtherFormat(Kind),
}

impl Transferred {
    /// Put what happened before in front of the updates.
    fn after(mut self, mut earlier: Vec<RefUpdate>) -> Self {
        if let Self::Done(received) = &mut self {
            earlier.append(&mut received.updates);
            received.updates = earlier;
        }
        self
    }

    pub(crate) fn in_this_format(self, repository: &gix::Repository) -> RemoteResult<Received> {
        match self {
            Self::Done(received) => Ok(received),
            Self::OtherFormat(theirs) => Err(RemoteError::Protocol {
                reason: format!(
                    "it has {theirs} object ids, and this repository has {} ones",
                    repository.object_hash(),
                ),
            }),
        }
    }
}

impl Transfer<'_> {
    pub(crate) fn run(&self, session: &Session) -> RemoteResult<Transferred> {
        let repository = self.remote.repo();
        let Link {
            transport,
            failures,
        } = connect(repository, &self.url, &Purpose::Fetch, session)?;
        let explain = |error| failures.explain(session, error);
        let progress = TransferProgress::new(&session.progress);
        let options = ref_map::Options {
            extra_refspecs: self.extra_refspecs.clone(),
            ..Default::default()
        };
        // The transport sees to the passwords, and the library asks for one only
        // after the transport failed.
        let prepared = self
            .remote
            .to_connection_with_transport(transport)
            .with_credentials(|_| Ok(None))
            .prepare_fetch(progress.sink(), options)
            .map_err(explain)?;
        let ref_map = prepared.ref_map().clone();
        if ref_map.object_hash != repository.object_hash() {
            return Ok(Transferred::OtherFormat(ref_map.object_hash));
        }
        let (mut updates, obstacles) = self.make_room(&ref_map)?;
        if !obstacles.is_empty() {
            drop(prepared);
            updates.extend(obstacles.updates());
            return Ok(self.run_without(&obstacles, session)?.after(updates));
        }
        let before = current_targets(repository, &ref_map)?;
        let keep_files = KeepFiles::of(repository.objects.store_ref().path().join("pack"));
        let outcome = prepared
            .with_reflog_message(RefLogMessage::Override {
                message: self.reflog.as_str().into(),
            })
            .with_write_packed_refs_only(self.into_packed_refs)
            .receive(progress.sink(), session.cancel.flag())
            .inspect_err(|_| keep_files.remove_new())
            .map_err(explain)
            .map_err(|error| unreadable::explain(error, repository, &ref_map, session))?;
        let update_refs = updated_refs(outcome.status);
        session.check_cancelled()?;
        updates.extend(self.describe(&update_refs, &ref_map, &before, session)?);
        Ok(Transferred::Done(Received {
            missing_tags: missing_tags(repository, &update_refs, &ref_map),
            ref_map,
            updates,
        }))
    }

    /// Prune if that is wanted. Returns what that deleted, and the refs that there is still no
    /// room for.
    fn make_room(&self, ref_map: &RefMap) -> RemoteResult<(Vec<RefUpdate>, Obstacles)> {
        let deleted = if self.prune {
            prune::delete_stale_refs(&self.remote, ref_map)?
        } else {
            Vec::new()
        };
        Ok((deleted, Obstacles::find(&self.remote, ref_map)?))
    }

    /// Begin anew without the refs that there is no room for. The library would write them all
    /// the same.
    fn run_without(&self, obstacles: &Obstacles, session: &Session) -> RemoteResult<Transferred> {
        let mut extra_refspecs = self.extra_refspecs.clone();
        extra_refspecs.extend(obstacles.exclusions()?);
        let transfer = Self {
            remote: self.remote.clone(),
            url: self.url.clone(),
            reflog: self.reflog.clone(),
            extra_refspecs,
            ..*self
        };
        transfer.run(session)
    }

    fn describe(
        &self,
        outcome: &Outcome,
        ref_map: &RefMap,
        before: &BTreeMap<BString, ObjectId>,
        session: &Session,
    ) -> RemoteResult<Vec<RefUpdate>> {
        let commit_graph = commit_graph(self.remote.repo());
        let mut ancestry = Ancestry::new(self.remote.repo(), commit_graph.as_ref(), session)?;
        let mut updates = Vec::new();
        for (update, mapping) in outcome.updates.iter().zip(&ref_map.mappings) {
            let is_tag_on_the_side = matches!(mapping.spec_index, SpecIndex::Implicit(_))
                && self.remote.fetch_tags() != Tags::All;
            let Some(name) = &mapping.local else {
                continue;
            };
            let old = before.get(name).copied();
            let new = mapping.remote.as_id().map(ToOwned::to_owned);
            let kind = match update.mode {
                Mode::NoChangeNeeded | Mode::ImplicitTagNotSentByRemote => continue,
                Mode::RejectedTagUpdate if is_tag_on_the_side => continue,
                Mode::New => RefUpdateKind::New,
                Mode::FastForward => RefUpdateKind::FastForward,
                Mode::Forced if self.loses_nothing(&mut ancestry, old, new)? => {
                    RefUpdateKind::FastForward
                }
                Mode::Forced => RefUpdateKind::Forced,
                Mode::RejectedNonFastForward if self.loses_nothing(&mut ancestry, old, new)? => {
                    self.move_ref(name, old, new)?;
                    RefUpdateKind::FastForward
                }
                // The library says this of every branch that is checked out, moved or not.
                Mode::RejectedCurrentlyCheckedOut { .. } if old == new => continue,
                _ => match rejection(&update.mode) {
                    Some(reason) => RefUpdateKind::Rejected(reason),
                    None => continue,
                },
            };
            updates.push(RefUpdate {
                name: ref_name(name)?,
                old,
                new,
                kind,
            });
        }
        Ok(updates)
    }

    /// Whether the old commit is still reachable from the new one. The library misses that if
    /// a commit claims to be older than its parents.
    fn loses_nothing(
        &self,
        ancestry: &mut Ancestry<'_>,
        old: Option<ObjectId>,
        new: Option<ObjectId>,
    ) -> RemoteResult<bool> {
        let (Some(old), Some(new)) = (old, new) else {
            return Ok(false);
        };
        let repository = self.remote.repo();
        for id in [old, new] {
            if repository.find_header(id)?.kind() != ObjectKind::Commit {
                return Ok(false);
            }
        }
        ancestry.is_ancestor(old, new)
    }

    fn move_ref(
        &self,
        name: &BString,
        old: Option<ObjectId>,
        new: Option<ObjectId>,
    ) -> RemoteResult<()> {
        if let (Some(old), Some(new)) = (old, new) {
            let expected = PreviousValue::MustExistAndMatch(Target::Object(old));
            let repository = self.remote.repo();
            repository.reference(name.as_bstr(), new, expected, self.reflog.as_str())?;
        }
        Ok(())
    }
}

fn rejection(mode: &Mode) -> Option<FetchRejection> {
    Some(match mode {
        Mode::RejectedNonFastForward => FetchRejection::LosesCommits,
        Mode::RejectedCurrentlyCheckedOut { .. } => FetchRejection::CheckedOut,
        Mode::RejectedTagUpdate => FetchRejection::TagExists,
        Mode::RejectedToReplaceWithUnborn => FetchRejection::Unborn,
        Mode::RejectedSourceObjectNotFound { .. } => FetchRejection::NotSent,
        Mode::NoChangeNeeded
        | Mode::FastForward
        | Mode::Forced
        | Mode::New
        | Mode::ImplicitTagNotSentByRemote => return None,
    })
}

/// What happened to the refs, which no longer need the keep file of a new pack.
fn updated_refs(status: Status) -> Outcome {
    match status {
        Status::NoPackReceived { update_refs, .. } => update_refs,
        Status::Change {
            write_pack_bundle,
            update_refs,
            ..
        } => {
            // The library leaves the file there if no ref was updated.
            drop(KeepFile::of(write_pack_bundle));
            update_refs
        }
    }
}

fn missing_tags(repository: &gix::Repository, outcome: &Outcome, ref_map: &RefMap) -> Vec<BString> {
    outcome
        .updates
        .iter()
        .zip(&ref_map.mappings)
        .filter(|(update, _)| update.mode == Mode::ImplicitTagNotSentByRemote)
        .filter_map(|(_, mapping)| match &mapping.remote {
            Source::Ref(Ref::Peeled {
                full_ref_name,
                object,
                ..
            }) if repository.has_object(object) => Some(full_ref_name.clone()),
            _ => None,
        })
        .collect()
}

/// What the refs that a fetch may change point at before it does.
fn current_targets(
    repository: &gix::Repository,
    ref_map: &RefMap,
) -> RemoteResult<BTreeMap<BString, ObjectId>> {
    let mut targets = BTreeMap::new();
    for name in ref_map
        .mappings
        .iter()
        .filter_map(|mapping| mapping.local.as_ref())
    {
        let reference = repository.try_find_reference(name)?;
        if let Some(id) = reference.as_ref().and_then(gix::Reference::try_id) {
            targets.insert(name.clone(), id.detach());
        }
    }
    Ok(targets)
}

pub(super) fn ref_name(name: &BString) -> RemoteResult<RefName> {
    RefName::new(name.clone()).map_err(|error| RemoteError::Protocol {
        reason: error.to_string(),
    })
}
