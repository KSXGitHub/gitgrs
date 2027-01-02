//! The hooks that take part in a commit.

use crate::{
    ChangeError, ChangeResult, HookCall, HookName, HookOutcome,
    hook::{run_afterwards, run_hook},
    message::{Encoded, tidy},
};
use bstr::{BString, ByteSlice};
use gitgrs_git::{Repository, Signature};
use gitgrs_worker::Cancel;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

pub(crate) struct CommitHooks<'run> {
    pub(crate) repository: &'run Repository,
    pub(crate) local: &'run gix::Repository,
    pub(crate) author: &'run Signature,
    pub(crate) cancel: &'run Cancel,
}

impl CommitHooks<'_> {
    fn run(&self, call: HookCall) -> ChangeResult<()> {
        run_hook(self.repository, call, self.cancel)?.into_result()?;
        Ok(())
    }

    pub(crate) fn pre_commit(&self) -> ChangeResult<()> {
        self.run(self.call(HookName::PreCommit, None))
    }

    /// Ask the hook about a merge that is in the index and in the working directory.
    pub(crate) fn pre_merge_commit(&self) -> ChangeResult<()> {
        self.run(self.call(HookName::PreMergeCommit, None))
    }

    /// Let the `commit-msg` hook see the message and change it.
    pub(crate) fn commit_msg(&self, message: Encoded) -> ChangeResult<Encoded> {
        let path = write_message(self.local, &message)?;
        self.check_message(path.clone())?;
        let message = read_back(&path, message)?;
        refuse_empty(&message)?;
        Ok(message)
    }

    /// Run `prepare-commit-msg` for the message in a file. `source` says where it comes from.
    pub(crate) fn prepare_message(&self, path: PathBuf, source: &str) -> ChangeResult<()> {
        let mut call = self.call(HookName::PrepareCommitMsg, Some(path));
        call.arguments.push(source.into());
        self.run(call)
    }

    /// Run `commit-msg` for the message in a file.
    pub(crate) fn check_message(&self, path: PathBuf) -> ChangeResult<()> {
        self.run(self.call(HookName::CommitMsg, Some(path)))
    }

    pub(super) fn post_commit(&self) -> HookOutcome {
        let call = self.call(HookName::PostCommit, None);
        run_afterwards(self.repository, call, self.cancel)
    }

    /// What git tells the hooks of a commit.
    pub(super) fn call(&self, name: HookName, argument: Option<PathBuf>) -> HookCall {
        let bytes = |text: &BString| OsString::from(text.to_os_str_lossy());
        let variable = |name: &str, value: OsString| (OsString::from(name), value);
        let author = self.author;
        let index = self.local.current_dir().join(self.local.index_path());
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
}

/// Take what the hooks have made of a message, which is cleaned. One that they leave alone is
/// not, because a cherry-pick keeps every byte.
pub(crate) fn read_back(path: &Path, message: Encoded) -> ChangeResult<Encoded> {
    let written = fs::read(path).map_err(ChangeError::file(path))?;
    let bytes = if message.bytes == written {
        message.bytes
    } else {
        tidy(&written)
    };
    Ok(Encoded {
        bytes,
        encoding: message.encoding,
    })
}

pub(crate) fn refuse_empty(message: &Encoded) -> ChangeResult<()> {
    if message.bytes.trim().is_empty() {
        return Err(ChangeError::EmptyMessage);
    }
    Ok(())
}

pub(crate) fn write_message(local: &gix::Repository, message: &Encoded) -> ChangeResult<PathBuf> {
    let path = message_path(local);
    fs::write(&path, &message.bytes).map_err(ChangeError::file(&path))?;
    Ok(path)
}

/// The file that the hooks find the message in.
pub(crate) fn message_path(local: &gix::Repository) -> PathBuf {
    let path = local.git_dir().join("COMMIT_EDITMSG");
    local.current_dir().join(path)
}
