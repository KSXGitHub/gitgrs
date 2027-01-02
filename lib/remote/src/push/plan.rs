use super::{
    Command, PushStatus, PushedRef, Rejection,
    advertisement::Advertisement,
    report_status::{Report, Verdict},
};
use crate::{
    RemoteResult, Session,
    ancestry::{Ancestry, commit_graph},
};
use gitgrs_git::{RefKind, RefName};
use gix::{ObjectId, Repository, bstr::BString, objs::Kind};

/// One ref of the remote to update.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PushSpec {
    /// What the ref is to point at. Without it, the ref is deleted.
    pub source: Option<PushSource>,
    pub destination: RefName,
    /// Update the ref even if this loses commits or moves a tag.
    pub force: bool,
    /// Reject the update if the ref points at anything else, whether it is forced
    /// or not. All zeros stand for a ref that does not exist.
    pub expected: Option<ObjectId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PushSource {
    /// What a ref of this repository points at, which may be a tag object.
    Ref(RefName),
    Object(ObjectId),
}

/// What a push does to each ref, in the order of its specs.
pub(super) struct Plan(Vec<Planned>);

pub(super) struct Planned {
    pub command: Command,
    /// What the `pre-push` hook gets to see as the local ref.
    pub source: BString,
    /// What happened, or nothing as long as the command is to be sent.
    status: Option<PushStatus>,
}

impl Plan {
    pub(super) fn new(
        repository: &Repository,
        specs: &[PushSpec],
        advertisement: &Advertisement,
        session: &Session,
    ) -> RemoteResult<Self> {
        let commit_graph = commit_graph(repository);
        let mut ancestry = Ancestry::new(repository, commit_graph.as_ref(), session)?;
        specs
            .iter()
            .map(|spec| Planned::new(repository, spec, advertisement, &mut ancestry))
            .collect::<RemoteResult<_>>()
            .map(Self)
    }

    /// Reject every command if one of the refs is rejected.
    pub(super) fn make_atomic(&mut self) {
        let is_rejected =
            |planned: &Planned| matches!(planned.status, Some(PushStatus::Rejected(_)));
        if self.0.iter().any(is_rejected) {
            for planned in &mut self.0 {
                planned
                    .status
                    .get_or_insert(PushStatus::Rejected(Rejection::Atomic));
            }
        }
    }

    /// What is to be sent to the server.
    pub(super) fn commands(&self) -> impl Iterator<Item = &Planned> {
        self.0.iter().filter(|planned| planned.status.is_none())
    }

    pub(super) fn has_commands(&self) -> bool {
        self.commands().next().is_some()
    }

    /// Take in what the server did with the commands.
    pub(super) fn settle(&mut self, report: &Report) {
        for planned in &mut self.0 {
            if planned.status.is_some() {
                continue;
            }
            planned.status = Some(match report.verdict(&planned.command.name) {
                Verdict::Accepted => PushStatus::Updated,
                Verdict::Refused(reason) => PushStatus::Rejected(Rejection::Remote(reason)),
            });
        }
    }

    pub(super) fn into_refs(self) -> Vec<PushedRef> {
        self.0
            .into_iter()
            .map(|planned| {
                let Command { name, old, new } = planned.command;
                PushedRef {
                    name,
                    old,
                    new,
                    status: planned.status.unwrap_or(PushStatus::UpToDate),
                }
            })
            .collect()
    }
}

impl Planned {
    fn new(
        repository: &Repository,
        spec: &PushSpec,
        advertisement: &Advertisement,
        ancestry: &mut Ancestry<'_>,
    ) -> RemoteResult<Self> {
        let (source, new) = match &spec.source {
            None => ("(delete)".into(), None),
            Some(PushSource::Object(id)) => (id.to_string().into(), Some(*id)),
            Some(PushSource::Ref(name)) => {
                let mut reference = repository.find_reference(name.as_bstr())?;
                let id = reference.follow_to_object()?.detach();
                (name.as_bstr().to_owned(), Some(id))
            }
        };
        let old = advertisement.target(&spec.destination);
        let command = Command {
            name: spec.destination.clone(),
            old,
            new,
        };
        let status = if old == new && new.is_some() {
            Some(PushStatus::UpToDate)
        } else {
            rejection(repository, spec, &command, advertisement, ancestry)?
                .map(PushStatus::Rejected)
        };
        Ok(Self {
            command,
            source,
            status,
        })
    }
}

fn rejection(
    repository: &Repository,
    spec: &PushSpec,
    command: &Command,
    advertisement: &Advertisement,
    ancestry: &mut Ancestry<'_>,
) -> RemoteResult<Option<Rejection>> {
    let is_stale = spec
        .expected
        .is_some_and(|expected| expected != command.old_id(expected.kind()));
    if is_stale {
        return Ok(Some(Rejection::Stale));
    }
    let Some(new) = command.new else {
        if command.old.is_none() {
            return Ok(Some(Rejection::NotFound));
        }
        let can_delete = advertisement.supports("delete-refs");
        return Ok((!can_delete).then_some(Rejection::CannotDelete));
    };
    match command.old {
        Some(old) if !spec.force => lost_commits(repository, ancestry, &command.name, old, new),
        _ => Ok(None),
    }
}

/// Why a ref must not move from `old` to `new` unless this is forced.
fn lost_commits(
    repository: &Repository,
    ancestry: &mut Ancestry<'_>,
    name: &RefName,
    old: ObjectId,
    new: ObjectId,
) -> RemoteResult<Option<Rejection>> {
    if name.kind() == RefKind::Tag {
        return Ok(Some(Rejection::TagExists));
    }
    if !repository.has_object(old) {
        return Ok(Some(Rejection::FetchFirst));
    }
    for id in [old, new] {
        if repository.find_header(id)?.kind() != Kind::Commit {
            return Ok(Some(Rejection::NotACommit));
        }
    }
    let is_fast_forward = ancestry.is_ancestor(old, new)?;
    Ok((!is_fast_forward).then_some(Rejection::NonFastForward))
}
