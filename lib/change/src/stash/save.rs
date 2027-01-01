use super::{list::withdraw, ref_name, signature};
use crate::{
    ChangeError, ChangeResult, Signing,
    commit::message_of,
    commit_object::Draft,
    content::Staged,
    head::{Head, tree_of},
    index::{LockedIndex, refuse_unresolved},
    inspect::{FileState, Inspector},
    message,
    reflog::one_line,
    refs::{prepare, target},
    staging::{Found, Reader, displace},
    transition::{Applied, LocalChanges, Transition, check},
    tree::write_tree,
    unfinished,
    worktree::{FsEdit, Occupant, Worktree},
};
use bstr::{BString, ByteSlice};
use gitgrs_git::{CommitId, RefName, RepoPath, Repository, Signature, TreeId};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use gix::{
    actor,
    index::entry::Stat,
    refs::{
        Target,
        store::WriteReflog,
        transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog},
    },
};
use std::collections::BTreeMap;

/// Set the local changes of tracked files aside, staged and not, and return to what
/// the commit that is checked out holds.
///
/// Untracked files stay, and so do changes of a file that `git update-index` marked as
/// one to skip. Without a `message`, the stash is named after the commit, as git does
/// it. Returns the commit of the stash.
pub fn save_stash(
    repository: &Repository,
    message: Option<&str>,
    cancel: &Cancel,
) -> ChangeResult<CommitId> {
    save_stash_on::<Host>(repository, message, cancel)
}

pub(crate) fn save_stash_on<Sys: FsEdit>(
    repository: &Repository,
    message: Option<&str>,
    cancel: &Cancel,
) -> ChangeResult<CommitId> {
    let mut local = repository.local();
    // Without its log, the list would hold one stash at most.
    local.refs.write_reflog = WriteReflog::Always;
    unfinished::refuse(&local)?;
    let mut index = LockedIndex::acquire(&local)?;
    refuse_unresolved(index.state())?;
    let head = Head::read(&local)?;
    let commit = head.commit().ok_or(ChangeError::NoCommitYet)?;
    let trees = Trees::collect(&local, &mut index, tree_of(&local, commit)?, cancel)?;
    let names = Names::new(&local, &head, commit)?;
    let author = signature(repository)?;
    let title = names.title(message);
    let stash = trees.store(&local, commit, &names, &title, &author)?;
    let added = prepare(&local, [push(&local, stash, &title)?])?;
    let transition = Transition::between_trees(&local, trees.files, trees.committed, &index)?;
    // Whatever ends the program from here on, the changes have a name.
    added.commit(&actor::Signature::from(&author))?;
    let replaced = transition
        .apply::<Sys>(&local, index, LocalChanges::SetAside, cancel)
        .and_then(Applied::commit::<Sys>);
    match replaced {
        Ok(()) => Ok(stash),
        // Nothing else may have all of the changes now.
        Err(cause @ ChangeError::Unrestored { .. }) => Err(ChangeError::StashKept {
            cause: Box::new(cause),
        }),
        Err(cause) => {
            // The changes are where they were. A stash too many is no harm.
            drop(withdraw(repository, stash));
            Err(cause)
        }
    }
}

/// What there is to set aside.
struct Trees {
    committed: TreeId,
    index: TreeId,
    files: TreeId,
}

impl Trees {
    /// Store what the index and the files hold. The index, in memory, then holds
    /// what the files do.
    fn collect(
        local: &gix::Repository,
        index: &mut LockedIndex,
        committed: TreeId,
        cancel: &Cancel,
    ) -> ChangeResult<Self> {
        let staged = write_tree(local, index.state())?;
        if !index.is_born() {
            return Err(ChangeError::NothingToStash);
        }
        capture(local, index, committed, cancel)?;
        let files = write_tree(local, index.state())?;
        if (staged, files) == (committed, committed) {
            return Err(ChangeError::NothingToStash);
        }
        Ok(Self {
            committed,
            index: staged,
            files,
        })
    }

    /// Make the two commits that git expects, of the index and of the files.
    fn store(
        &self,
        local: &gix::Repository,
        head: CommitId,
        names: &Names,
        title: &[u8],
        author: &Signature,
    ) -> ChangeResult<CommitId> {
        let store = |tree, parents, text: &[u8]| {
            let draft = Draft {
                tree,
                parents,
                author,
                committer: author,
                message: message::encode(local, text)?,
                extra_headers: Vec::new(),
            };
            draft.store(local, Signing::Never)
        };
        let text = [b"index on ", names.place.as_bytes(), b"\n"].concat();
        let index = store(self.index, vec![head], &text)?;
        store(self.files, vec![head, index], title)
    }
}

/// What git calls the commit that is checked out.
struct Names {
    branch: BString,
    /// The branch and the commit.
    place: BString,
}

impl Names {
    fn new(local: &gix::Repository, head: &Head, commit: CommitId) -> ChangeResult<Self> {
        let branch = match head.ref_name().and_then(RefName::branch) {
            Some(branch) => branch.as_bstr().to_owned(),
            None => "(no branch)".into(),
        };
        let id = local.find_commit(commit.object_id())?.id().shorten_or_id();
        let message = message_of(local, commit)?;
        let title = message.trim_start().split("\n\n").next();
        let title = one_line(title.unwrap_or_default().into());
        let id = format!(": {id} ");
        Ok(Self {
            place: [branch.as_bytes(), id.as_bytes(), &title].concat().into(),
            branch,
        })
    }

    /// What the stash is called in the list.
    fn title(&self, message: Option<&str>) -> Vec<u8> {
        match message {
            Some(message) => [b"On ", self.branch.as_bytes(), b": ", message.as_bytes()].concat(),
            None => [b"WIP on ", self.place.as_bytes()].concat(),
        }
    }
}

/// The edit that puts a stash on top of the list.
fn push(local: &gix::Repository, stash: CommitId, title: &[u8]) -> ChangeResult<RefEdit> {
    let name = ref_name()?;
    Ok(RefEdit {
        change: Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: true,
                message: one_line(title.into()),
            },
            expected: match target(local, &name)? {
                Some(newest) => PreviousValue::MustExistAndMatch(newest),
                None => PreviousValue::MustNotExist,
            },
            new: Target::Object(stash.object_id()),
        },
        name: name.into(),
        deref: false,
    })
}

/// Make the index, in memory, hold every tracked file as it is on disk. Files that
/// the commit has and the index does not are still tracked for this purpose, since
/// the commit will replace them.
fn capture(
    local: &gix::Repository,
    index: &mut LockedIndex,
    committed: TreeId,
    cancel: &Cancel,
) -> ChangeResult<()> {
    let mut capture = Capture {
        reader: Reader::new(local, index.state())?,
        staged: BTreeMap::new(),
        stats: Vec::new(),
    };
    let worktree = Worktree::of(local)?;
    let mut inspector = Inspector::new(local, &worktree, index.state())?;
    for entry in index.state().entries() {
        check(cancel)?;
        let path = RepoPath::from(entry.path(index.state()));
        if inspector.is_left_out(&path, entry)? {
            continue;
        }
        match inspector.file_state(&path, entry, index.state())? {
            FileState::Unchanged(_) => {}
            FileState::Missing => {
                capture.staged.insert(path, Staged::Nothing);
            }
            FileState::Changed => capture.read(path)?,
        }
    }
    let committed = local.index_from_tree(&committed.object_id())?;
    for entry in committed.entries() {
        check(cancel)?;
        let path = RepoPath::from(entry.path(&committed));
        if index.state().entry_range(path.as_bstr()).is_none()
            && matches!(worktree.occupant(&path)?, Occupant::Entry(_))
        {
            capture.read(path)?;
        }
    }
    let Capture {
        mut staged, stats, ..
    } = capture;
    displace(index.state(), &mut staged);
    index.stage(&staged);
    for (path, stat) in stats {
        index.record_stat(&path, stat);
    }
    Ok(())
}

struct Capture<'run> {
    reader: Reader<'run>,
    staged: BTreeMap<RepoPath, Staged>,
    stats: Vec<(RepoPath, Stat)>,
}

impl Capture<'_> {
    fn read(&mut self, path: RepoPath) -> ChangeResult<()> {
        match self.reader.read(&path)? {
            Found::AsStaged => {}
            Found::Nothing => {
                self.staged.insert(path, Staged::Nothing);
            }
            Found::Content(content, stat) => {
                self.stats.extend(stat.map(|stat| (path.clone(), stat)));
                self.staged.insert(path, Staged::Content(content));
            }
        }
        Ok(())
    }
}
