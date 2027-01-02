pub(crate) use initial_message::message_of;
pub use initial_message::{InitialMessage, TemplateFailure, initial_message};

use crate::{
    ChangeError, ChangeResult, HookCall, HookName, HookOutcome, Unfinished,
    commit_object::{Draft, Signing},
    head::{Head, tree_of},
    hook::{run_afterwards, run_hook},
    index::snapshot,
    message::{self, Encoded, tidy, tidy_message},
    refs::{edit, update},
    transition::check,
    tree::write_tree,
    unfinished::{self, CHERRY_PICK_HEAD, MERGE_HEAD},
};
use bstr::{BString, ByteSlice};
use gitgrs_git::{CommitId, RefName, Repository, Role, Signature, TreeId};
use gitgrs_worker::Cancel;
use gix::actor;
use std::{ffi::OsString, fs, path::PathBuf};

mod initial_message;

/// What to commit besides the index.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CommitRequest {
    /// It is cleaned with [`tidy_message`] first.
    pub message: String,
    pub position: Position,
    /// The [`staged_tree`] that the user has seen. If the index makes another one by now, the
    /// commit fails with [`ChangeError::IndexMoved`]. What a hook stages after that is in it.
    pub tree: Option<TreeId>,
    /// Without one, it is the author of the commit that is amended or picked, or else
    /// the configured one.
    pub author: Option<Signature>,
    /// Certify the commit in the name of the committer.
    pub sign_off: bool,
    /// Accept an index that holds nothing new.
    pub allow_empty: bool,
    /// Run neither `pre-commit` nor `commit-msg`, which are the hooks that can refuse.
    pub skip_hooks: bool,
    pub signing: Signing,
}

/// Where a commit goes. Naming the commit that the user has seen keeps the user from
/// changing one that another program has made since, which fails with
/// [`ChangeError::HeadMoved`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Position {
    /// On top of whatever is checked out by then.
    #[default]
    AfterAny,
    /// On top of this commit, or at the start of a branch that has none.
    After(Option<CommitId>),
    /// In the place of this commit, which amends it.
    Replacing(CommitId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Committed {
    pub commit: CommitId,
    /// How the `post-commit` hook went.
    pub hook: HookOutcome,
}

/// What the index holds now, as the tree of a commit that no hook has changed.
pub fn staged_tree(repository: &Repository) -> ChangeResult<TreeId> {
    let local = repository.local();
    let index = snapshot(&local)?;
    write_tree(&local, &index)
}

/// Commit the index to the branch that is checked out, or to a detached `HEAD`.
///
/// During a merge, a cherry-pick or a revert, this finishes it.
pub fn commit(
    repository: &Repository,
    request: &CommitRequest,
    cancel: &Cancel,
) -> ChangeResult<Committed> {
    let local = repository.local();
    let run = Run::prepare(repository, &local, request, cancel)?;
    if let Some(seen) = request.tree
        && seen != staged_tree(repository)?
    {
        return Err(ChangeError::IndexMoved);
    }
    run.pre_commit()?;
    let tree = run.tree()?;
    let message = run.encoded(&run.message()?)?;
    let log = [run.log_prefix.as_bytes(), &message.subject()].concat();
    check(cancel)?;
    let draft = Draft {
        tree,
        parents: run.parents.clone(),
        author: &run.author,
        committer: &run.committer,
        message,
        extra_headers: run.extra_headers.clone(),
    };
    let commit = draft.store(&local, request.signing)?;
    let previous = run.head.commit().map(CommitId::object_id);
    let head = RefName::new("HEAD")?;
    edit(
        &local,
        [update(head, previous, commit.object_id(), log)],
        &actor::Signature::from(&run.committer),
    )?;
    unfinished::clean_up(&local)?;
    let call = run.hook(HookName::PostCommit, None);
    Ok(Committed {
        commit,
        hook: run_afterwards(repository, call, cancel),
    })
}

impl Position {
    fn replaced(self) -> Option<CommitId> {
        match self {
            Self::Replacing(commit) => Some(commit),
            Self::AfterAny | Self::After(_) => None,
        }
    }

    /// Refuse to go on if another commit is checked out than the user has seen.
    fn check(self, head: &Head) -> ChangeResult<()> {
        let found = head.commit();
        let expected = match self {
            Self::AfterAny => return Ok(()),
            Self::After(expected) => expected,
            Self::Replacing(_) if found.is_none() => return Err(ChangeError::NoCommitYet),
            Self::Replacing(commit) => Some(commit),
        };
        if found == expected {
            Ok(())
        } else {
            Err(ChangeError::HeadMoved { expected, found })
        }
    }
}

/// A commit in the making.
struct Run<'run> {
    repository: &'run Repository,
    local: &'run gix::Repository,
    request: &'run CommitRequest,
    cancel: &'run Cancel,
    head: Head,
    parents: Vec<CommitId>,
    author: Signature,
    committer: Signature,
    /// What an amended commit says that this program does not know.
    extra_headers: Vec<(BString, BString)>,
    log_prefix: &'static str,
}

impl<'run> Run<'run> {
    fn prepare(
        repository: &'run Repository,
        local: &'run gix::Repository,
        request: &'run CommitRequest,
        cancel: &'run Cancel,
    ) -> ChangeResult<Self> {
        let head = Head::read(local)?;
        let committer = repository.signature(Role::Committer)??;
        let unfinished = unfinished::current(local);
        let replaced = request.position.replaced();
        if replaced.is_some()
            && let Some(unfinished @ (Unfinished::Merge | Unfinished::CherryPick)) = unfinished
        {
            return Err(ChangeError::Unfinished(unfinished));
        }
        request.position.check(&head)?;
        let picked = unfinished::read_commits(local, CHERRY_PICK_HEAD)?;
        let merged = unfinished::read_commits(local, MERGE_HEAD)?;
        let log_prefix = match (&head, replaced) {
            (_, Some(_)) => "commit (amend): ",
            (Head::Unborn(_), _) => "commit (initial): ",
            _ if !merged.is_empty() => "commit (merge): ",
            _ if !picked.is_empty() => "commit (cherry-pick): ",
            _ => "commit: ",
        };
        let author = match (&request.author, replaced.or(picked.first().copied())) {
            (Some(author), _) => author.clone(),
            (None, Some(commit)) => repository.commit(commit)?.author,
            (None, None) => repository.signature(Role::Author)??,
        };
        let parents = match replaced {
            Some(commit) => repository.commit(commit)?.parents,
            None => head.commit().into_iter().chain(merged).collect(),
        };
        let extra_headers = match replaced {
            Some(commit) => extra_headers(local, commit)?,
            None => Vec::new(),
        };
        Ok(Self {
            repository,
            local,
            request,
            cancel,
            head,
            parents,
            author,
            committer,
            extra_headers,
            log_prefix,
        })
    }

    fn hook(&self, name: HookName, argument: Option<PathBuf>) -> HookCall {
        hook_call(self.local, name, argument, &self.author)
    }

    fn pre_commit(&self) -> ChangeResult<()> {
        if self.request.skip_hooks {
            return Ok(());
        }
        let call = self.hook(HookName::PreCommit, None);
        run_hook(self.repository, call, self.cancel)?.into_result()?;
        Ok(())
    }

    /// The tree to commit. The hook may have staged something, so this reads the
    /// index anew.
    fn tree(&self) -> ChangeResult<TreeId> {
        let index = snapshot(self.local)?;
        let tree = write_tree(self.local, &index)?;
        let is_new = match self.head.commit() {
            Some(commit) => tree != tree_of(self.local, commit)?,
            None => tree.object_id() != self.local.empty_tree().id,
        };
        let is_amended = self.request.position.replaced().is_some();
        let is_merge = !is_amended && self.parents.len() > 1;
        if is_new || is_merge || is_amended || self.request.allow_empty {
            Ok(tree)
        } else {
            Err(ChangeError::NothingToCommit)
        }
    }

    fn message(&self) -> ChangeResult<String> {
        let text = tidy_message(&self.request.message);
        if text.is_empty() {
            return Err(ChangeError::EmptyMessage);
        }
        Ok(if self.request.sign_off {
            message::sign_off(&text, &self.committer.identity)
        } else {
            text
        })
    }

    fn encoded(&self, text: &str) -> ChangeResult<Encoded> {
        let message = message::encode(self.local, text.as_bytes())?;
        if self.request.skip_hooks {
            write_message(self.local, &message)?;
            return Ok(message);
        }
        pass_commit_msg(
            self.repository,
            self.local,
            message,
            &self.author,
            self.cancel,
        )
    }
}

fn write_message(local: &gix::Repository, message: &Encoded) -> ChangeResult<PathBuf> {
    let path = message_path(local);
    fs::write(&path, &message.bytes).map_err(ChangeError::file(&path))?;
    Ok(path)
}

/// Let the `commit-msg` hook see the message and change it. What the hook writes is
/// cleaned. A message that it leaves alone is not, because a cherry-pick keeps every byte.
pub(crate) fn pass_commit_msg(
    repository: &Repository,
    local: &gix::Repository,
    message: Encoded,
    author: &Signature,
    cancel: &Cancel,
) -> ChangeResult<Encoded> {
    let path = write_message(local, &message)?;
    let call = hook_call(local, HookName::CommitMsg, Some(path.clone()), author);
    run_hook(repository, call, cancel)?.into_result()?;
    let written = fs::read(&path).map_err(ChangeError::file(&path))?;
    let bytes = if message.bytes == written {
        message.bytes
    } else {
        tidy(&written)
    };
    if bytes.trim().is_empty() {
        return Err(ChangeError::EmptyMessage);
    }
    Ok(Encoded {
        bytes,
        encoding: message.encoding,
    })
}

/// The file that the hooks find the message in.
fn message_path(local: &gix::Repository) -> PathBuf {
    let path = local.git_dir().join("COMMIT_EDITMSG");
    local.current_dir().join(path)
}

/// What git tells the hooks of a commit.
fn hook_call(
    local: &gix::Repository,
    name: HookName,
    argument: Option<PathBuf>,
    author: &Signature,
) -> HookCall {
    let bytes = |text: &BString| OsString::from(text.to_os_str_lossy());
    let variable = |name: &str, value: OsString| (OsString::from(name), value);
    let index = local.current_dir().join(local.index_path());
    HookCall {
        environment: vec![
            variable("GIT_INDEX_FILE", index.into_os_string()),
            // No terminal is there to edit anything in.
            variable("GIT_EDITOR", ":".into()),
            variable("GIT_AUTHOR_NAME", bytes(&author.identity.name)),
            variable("GIT_AUTHOR_EMAIL", bytes(&author.identity.email)),
            variable(
                "GIT_AUTHOR_DATE",
                format!("@{}", author.timestamp.time()).into(),
            ),
        ],
        ..HookCall::new(name, argument)
    }
}

/// What a commit says besides what [`Draft`] has a place for, without the
/// signature, which fits no other commit.
fn extra_headers(
    local: &gix::Repository,
    commit: CommitId,
) -> ChangeResult<Vec<(BString, BString)>> {
    let commit = local.find_commit(commit.object_id())?;
    let headers = commit.decode()?.extra_headers;
    Ok(headers
        .into_iter()
        .filter(|(name, _)| !name.starts_with(b"gpgsig"))
        .map(|(name, value)| (name.to_owned(), value.into_owned()))
        .collect())
}

#[cfg(test)]
mod tests;
