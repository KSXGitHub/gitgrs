use crate::{
    ChangeError, ChangeResult, HookCall, HookOutcome, Unfinished, Unrestored,
    content::{Content, Sides},
    head::{Destination as NewHead, LockedHead},
    hook::run_afterwards,
    index::{LockedIndex, refuse_staged_changes, refuse_unresolved},
    message,
    place::Place,
    reflog,
    three_way::Merged,
    transition::{LocalChanges, Transition},
    unfinished::{
        self, AUTO_MERGE, CHERRY_PICK_HEAD, MERGE_HEAD, MERGE_MODE, MERGE_MSG, ORIG_HEAD,
        REVERT_HEAD,
    },
};
use bstr::{BStr, BString, ByteSlice, ByteVec};
use gitgrs_git::{
    CommitId, Conflict, FileMode, FileVersion, RefName, RepoPath, Repository, Source, TreeId,
};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use gix::index::entry::Mode;

/// A merge, a cherry-pick or a revert that the user has to settle. Nothing has
/// changed yet.
///
/// [`checkout_conflicts`] writes it to the working directory.
#[derive(Clone, Debug)]
pub struct Conflicts {
    /// In the order of the paths.
    pub files: Vec<Conflict>,
    pub(crate) place: Place,
    pub(crate) merged: Merged,
    pub(crate) stopped: Stopped,
    /// What the commit that ends it will say, unless the user changes it.
    pub(crate) message: BString,
}

/// The operation that stopped, and the commit that it was to bring in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stopped {
    Merge {
        commit: CommitId,
        may_fast_forward: bool,
    },
    CherryPick(CommitId),
    Revert(CommitId),
}

impl Stopped {
    /// Tell the next commit, of this program or of git, what it ends. What makes the
    /// operation one in progress comes last.
    pub(crate) fn write_state(
        &self,
        local: &gix::Repository,
        tip: CommitId,
        tree: TreeId,
        message: &BStr,
    ) -> ChangeResult<()> {
        unfinished::write(local, MERGE_MSG, message)?;
        unfinished::write_id(local, AUTO_MERGE, tree)?;
        match self {
            Stopped::Merge {
                commit,
                may_fast_forward,
            } => {
                let mode = if *may_fast_forward { "" } else { "no-ff" };
                unfinished::write(local, MERGE_MODE, mode)?;
                unfinished::write_id(local, ORIG_HEAD, tip)?;
                unfinished::write_id(local, MERGE_HEAD, commit)
            }
            Stopped::CherryPick(commit) => unfinished::write_id(local, CHERRY_PICK_HEAD, commit),
            Stopped::Revert(commit) => unfinished::write_id(local, REVERT_HEAD, commit),
        }
    }

    /// Whether the operation still waits, and nobody has ended it since
    /// [`Self::write_state`].
    pub(crate) fn is_waiting(&self, local: &gix::Repository) -> ChangeResult<bool> {
        let (name, commit) = self.mark();
        Ok(unfinished::read_commits(local, name)? == [commit])
    }

    /// The file that makes the operation one in progress, and the commit that it names.
    fn mark(&self) -> (&'static str, CommitId) {
        match self {
            Self::Merge { commit, .. } => (MERGE_HEAD, *commit),
            Self::CherryPick(commit) => (CHERRY_PICK_HEAD, *commit),
            Self::Revert(commit) => (REVERT_HEAD, *commit),
        }
    }

    /// What to say if the operation is over before its commit is made.
    pub(crate) fn ended_by_others(&self) -> ChangeError {
        let (name, _) = self.mark();
        match RefName::new(name) {
            Ok(name) => ChangeError::RefMoved(name),
            Err(error) => error.into(),
        }
    }

    /// The second parent of the commit, if it is a merge.
    pub(crate) fn merged(&self) -> Option<CommitId> {
        match self {
            Self::Merge { commit, .. } => Some(*commit),
            Self::CherryPick(_) | Self::Revert(_) => None,
        }
    }

    pub(crate) fn operation(&self) -> Unfinished {
        match self {
            Self::Merge { .. } => Unfinished::Merge,
            Self::CherryPick(_) => Unfinished::CherryPick,
            Self::Revert(_) => Unfinished::Revert,
        }
    }
}

impl Conflicts {
    pub(crate) fn new(place: Place, merged: Merged, stopped: Stopped, message: BString) -> Self {
        Self {
            files: describe(&merged),
            place,
            merged,
            stopped,
            message,
        }
    }
}

/// The conflicts of a merge, as the status of a working directory has them.
pub(crate) fn describe(merged: &Merged) -> Vec<Conflict> {
    let conflicts = merged.conflicts.iter();
    conflicts
        .map(|(path, Sides { base, ours, theirs })| {
            let version = |content: &Option<Content>| version(path, content.as_ref()?);
            Conflict {
                path: path.clone(),
                base: version(base),
                ours: version(ours),
                theirs: version(theirs),
            }
        })
        .collect()
}

fn version(path: &RepoPath, content: &Content) -> Option<FileVersion> {
    let mode = match content.mode {
        Mode::FILE => FileMode::Regular,
        Mode::FILE_EXECUTABLE => FileMode::Executable,
        Mode::SYMLINK => FileMode::Symlink,
        Mode::COMMIT => FileMode::Submodule,
        _ => return None,
    };
    let source = if mode == FileMode::Submodule {
        Source::Commit(content.id.into())
    } else {
        Source::Blob(content.id.into())
    };
    Some(FileVersion {
        path: path.clone(),
        mode,
        source,
    })
}

/// Write the files with conflict markers, and let the next commit finish the
/// operation, as after a `git merge` that failed.
///
/// A branch that is not checked out is checked out first. Returns how the
/// `post-checkout` hook went. Nothing may be staged, and a local change that would be
/// overwritten is [`ChangeError::Collisions`].
pub fn checkout_conflicts(
    repository: &Repository,
    conflicts: &Conflicts,
    cancel: &Cancel,
) -> ChangeResult<HookOutcome> {
    let local = repository.local();
    unfinished::refuse(&local)?;
    let index = LockedIndex::acquire(&local)?;
    refuse_unresolved(index.state())?;
    let head = LockedHead::acquire(&local)?;
    let place = conflicts.place.resolve_again(&local)?;
    let old = head.current.tree(&local)?;
    refuse_staged_changes(&local, old, index.state())?;
    let before = head.current.commit();
    let author = reflog::author(repository)?;
    let destination = NewHead {
        branch: place.branch,
        commit: place.tip,
    };
    let finish = || {
        conflicts.write_state(&local)?;
        if place.is_head {
            return Ok(());
        }
        head.switch(&local, &destination, &author)
    };
    Transition::to_merged(&local, old, &conflicts.merged, &index)?
        .apply::<Host>(&local, index, LocalChanges::Protect, cancel)?
        .commit_after::<Host>(|| finish().map_err(|cause| forget(&local, cause)))?;
    if place.is_head {
        return Ok(HookOutcome::Absent);
    }
    let call = HookCall::after_checkout(before, destination.commit);
    Ok(run_afterwards(repository, call, cancel))
}

/// Take back what says that an operation waits.
pub(crate) fn forget(local: &gix::Repository, cause: ChangeError) -> ChangeError {
    match unfinished::clean_up(local) {
        Ok(()) => cause,
        Err(source) => cause.with_unrestored(vec![Unrestored {
            path: local.git_dir().to_owned(),
            kept_as: None,
            source: Box::new(source),
        }]),
    }
}

impl Conflicts {
    fn write_state(&self, local: &gix::Repository) -> ChangeResult<()> {
        let message = message::encode(local, &self.message_with_list())?;
        self.stopped.write_state(
            local,
            self.place.tip,
            self.merged.tree,
            message.bytes.as_bstr(),
        )
    }

    fn message_with_list(&self) -> BString {
        let mut text = BString::from(self.message.trim_end());
        text.push_str("\n\n# Conflicts:\n");
        for path in self.merged.conflicts.keys() {
            // Every line has to be a comment, as git writes it.
            text.push_str("#\t");
            text.push_str(path.as_bstr().replace("\n", "\n# "));
            text.push(b'\n');
        }
        text
    }
}
