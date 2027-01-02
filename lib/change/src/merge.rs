use crate::{
    ChangeError, ChangeResult, Committed, Conflicts, Destination,
    conflict::Stopped,
    message,
    place::{Addition, Advance, Log, Place, after_merge},
    reflog,
    three_way::merge_commits,
    transition::check,
};
use bstr::{BStr, BString, ByteSlice, ByteVec};
use gitgrs_git::{CommitId, RefKind, RefName, Repository};
use gitgrs_worker::Cancel;
use gix::glob::wildmatch;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MergeSource {
    Ref(RefName),
    Commit(CommitId),
}

/// Whether a branch without commits of its own may simply move to the merged commit.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FastForward {
    Allow,
    /// Record every merge as a commit.
    #[default]
    Never,
}

#[derive(Clone, Debug)]
pub enum MergeOutcome {
    /// The destination has the commit already.
    AlreadyUpToDate,
    /// The destination is now at the merged commit itself.
    FastForwarded(Committed),
    Merged(Committed),
    Conflicts(Conflicts),
}

/// Merge a commit into a branch.
///
/// A merge without conflicts is committed, with the message that git would give it.
/// It fails with [`ChangeError::Collisions`] if it would overwrite local changes, and with
/// [`ChangeError::Uncommitted`] if it is prepared and a hook, say, refuses the commit.
/// After a merge with conflicts nothing has changed.
pub fn merge(
    repository: &Repository,
    source: &MergeSource,
    destination: &Destination,
    fast_forward: FastForward,
    cancel: &Cancel,
) -> ChangeResult<MergeOutcome> {
    let local = repository.local();
    let place = Place::resolve(&local, destination)?;
    let theirs = source.commit(&local)?;
    let bases = local.merge_bases_many(place.tip.object_id(), &[theirs.object_id()])?;
    let is_base = |commit: CommitId| bases.iter().any(|base| *base == commit.object_id());
    if bases.is_empty() {
        return Err(ChangeError::Unrelated);
    }
    if is_base(theirs) {
        return Ok(MergeOutcome::AlreadyUpToDate);
    }
    let name = source.log_name();
    if fast_forward == FastForward::Allow && is_base(place.tip) {
        let author = reflog::author(repository)?;
        let log = source.log("Fast-forward");
        let advance = Advance {
            to: theirs,
            log,
            author: &author,
            is_merge: true,
        };
        place.advance(&local, advance, cancel)?;
        return Ok(MergeOutcome::FastForwarded(Committed {
            commit: theirs,
            hook: place.run_afterwards(repository, after_merge(), cancel),
        }));
    }
    let text = source.message(&local, &place)?;
    let merged = merge_commits(&local, place.tip, theirs, name.as_bstr())?;
    check(cancel)?;
    let stopped = Stopped::Merge {
        commit: theirs,
        may_fast_forward: fast_forward == FastForward::Allow,
    };
    if !merged.is_clean {
        return Ok(MergeOutcome::Conflicts(Conflicts::new(
            place, merged, stopped, text,
        )));
    }
    let addition = Addition {
        tree: merged.tree,
        operation: stopped,
        author: None,
        message: message::encode(&local, &text)?,
        // The words that git's own log has, which other programs look for.
        log: Log::Fixed(source.log("Merge made by the 'ort' strategy.")),
    };
    addition
        .commit(repository, &local, &place, cancel)
        .map(MergeOutcome::Merged)
}

impl MergeSource {
    fn commit(&self, local: &gix::Repository) -> ChangeResult<CommitId> {
        Ok(match self {
            Self::Ref(name) => {
                let mut reference = local.find_reference(name.full_name())?;
                reference.peel_to_commit()?.id.into()
            }
            Self::Commit(commit) => *commit,
        })
    }

    /// What the logs say about the merge.
    fn log(&self, how: &str) -> BString {
        bytes(&[b"merge ", &self.log_name(), b": ", how.as_bytes()])
    }

    fn log_name(&self) -> BString {
        match self {
            Self::Ref(name) => name.short().to_owned(),
            Self::Commit(commit) => commit.to_string().into(),
        }
    }

    fn message(&self, local: &gix::Repository, place: &Place) -> ChangeResult<BString> {
        let kind = match self {
            Self::Commit(_) => "commit",
            Self::Ref(name) => match name.kind() {
                RefKind::Branch => "branch",
                RefKind::RemoteBranch => "remote-tracking branch",
                RefKind::Tag => "tag",
                _ => "commit",
            },
        };
        let mut message = bytes(&[b"Merge ", kind.as_bytes(), b" '", &self.log_name(), b"'"]);
        match &place.branch {
            Some(branch) if is_suppressed(local, branch.as_bstr()) => {}
            Some(branch) => {
                message.push_str(" into ");
                message.push_str(branch.as_bstr());
            }
            None => message.push_str(" into HEAD"),
        }
        message.push(b'\n');
        if let Some(annotation) = self.annotation(local)? {
            message.push(b'\n');
            message.push_str(&annotation);
        }
        Ok(message)
    }

    /// The message of an annotated tag.
    fn annotation(&self, local: &gix::Repository) -> ChangeResult<Option<BString>> {
        let Self::Ref(name) = self else {
            return Ok(None);
        };
        let reference = local.find_reference(name.full_name())?;
        let Some(id) = reference.try_id() else {
            return Ok(None);
        };
        let Ok(tag) = id.object()?.try_into_tag() else {
            return Ok(None);
        };
        let text = message::tidy(tag.decode()?.message);
        Ok(Some(text).filter(|text| !text.is_empty()))
    }
}

fn bytes(parts: &[&[u8]]) -> BString {
    parts.concat().into()
}

/// Whether merges into this branch do not say so, as it is the one that everything
/// is merged into.
fn is_suppressed(local: &gix::Repository, branch: &BStr) -> bool {
    let config = local.config_snapshot();
    let Some(patterns) = config.plumbing().strings("merge.suppressDest") else {
        return branch == "master" || branch == "main";
    };
    patterns
        .iter()
        // An empty one takes back those of the files read before.
        .rev()
        .take_while(|pattern| !pattern.is_empty())
        .any(|pattern| {
            wildmatch(
                pattern.as_bstr(),
                branch,
                wildmatch::Mode::NO_MATCH_SLASH_LITERAL,
            )
        })
}

#[cfg(test)]
mod tests;
