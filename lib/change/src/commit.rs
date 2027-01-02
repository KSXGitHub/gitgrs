pub(crate) use hooks::CommitHooks;
pub(crate) use initial_message::message_of;
pub use initial_message::{InitialMessage, TemplateFailure, initial_message};

use crate::{
    ChangeError, ChangeResult, HookCall, HookOutcome, Unfinished,
    commit_object::{Draft, Signing},
    head::{Head, tree_of},
    hook::run_afterwards,
    index::snapshot,
    message::{self, Encoded, tidy_message},
    refs::{edit, update},
    transition::check,
    tree::write_tree,
    unfinished::{self, CHERRY_PICK_HEAD, MERGE_HEAD},
};
use bstr::BString;
use gitgrs_git::{CommitId, RefName, Repository, Role, Signature, TreeId};
use gitgrs_worker::Cancel;
use gix::actor;
use hooks::write_message;

mod hooks;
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
    /// How the `post-commit` hook went, and after it `post-rewrite` if a commit was amended.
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
    let mut hook = run.hooks().post_commit();
    if let Some(amended) = request.position.replaced() {
        let call = HookCall::after_amend(amended, commit);
        hook = hook.and(run_afterwards(repository, call, cancel));
    }
    Ok(Committed { commit, hook })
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

    fn hooks(&self) -> CommitHooks<'_> {
        CommitHooks {
            repository: self.repository,
            local: self.local,
            index: self.local.current_dir().join(self.local.index_path()),
            author: &self.author,
            cancel: self.cancel,
        }
    }

    fn pre_commit(&self) -> ChangeResult<()> {
        if self.request.skip_hooks {
            return Ok(());
        }
        self.hooks().pre_commit()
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
        self.hooks().commit_msg(message)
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
