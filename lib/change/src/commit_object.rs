//! Storing a commit, which no reference points at yet.

use crate::{
    ChangeError, ChangeResult,
    message::{Encoded, encode_text, mend_utf8},
};
use bstr::{BString, ByteSlice};
use gitgrs_git::{CommitId, Signature, TreeId};
use gix::{
    actor,
    error::MetadataValue,
    objs::{self, signature::sign::Options},
};
use std::ffi::OsString;

/// Whether a commit gets a cryptographic signature.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Signing {
    /// If `commit.gpgSign` is set.
    #[default]
    AsConfigured,
    Always,
    Never,
}

pub(crate) struct Draft<'run> {
    pub(crate) tree: TreeId,
    pub(crate) parents: Vec<CommitId>,
    pub(crate) author: &'run Signature,
    pub(crate) committer: &'run Signature,
    pub(crate) message: Encoded,
    /// Headers that this program does not know.
    pub(crate) extra_headers: Vec<(BString, BString)>,
}

impl Draft<'_> {
    pub(crate) fn store(self, local: &gix::Repository, signing: Signing) -> ChangeResult<CommitId> {
        for parent in &self.parents {
            // Git reads no branch any more that has anything else for a parent.
            local.find_commit(parent.object_id())?;
        }
        let message = match self.message.encoding {
            None => mend_utf8(&self.message.bytes).into(),
            Some(_) => self.message.bytes,
        };
        let encoding = self.message.encoding.as_ref();
        let encoded = |person: &Signature| actor::Signature {
            name: encode_text(person.identity.name.as_bstr(), encoding),
            email: encode_text(person.identity.email.as_bstr(), encoding),
            time: person.timestamp.time(),
        };
        let (author, committer) = (encoded(self.author), encoded(self.committer));
        let commit = objs::Commit {
            tree: self.tree.object_id(),
            parents: self.parents.into_iter().map(CommitId::object_id).collect(),
            author,
            committer,
            encoding: self.message.encoding,
            message,
            extra_headers: self.extra_headers,
        };
        let options = match signing {
            Signing::Never => None,
            Signing::Always => Some(local.commit_signing_options()),
            Signing::AsConfigured => local.commit_signing_options_if_enabled().transpose(),
        };
        let commit = match options.transpose().map_err(|error| refused(&error))? {
            Some(options) => sign(commit, in_worktree(options, local))?,
            None => commit,
        };
        Ok(local.write_object(&commit)?.detach().into())
    }
}

/// Whether [`Signing::AsConfigured`] starts a program that signs.
pub(crate) fn is_signing_configured(local: &gix::Repository) -> ChangeResult<bool> {
    let options = local.commit_signing_options_if_enabled();
    Ok(options.map_err(|error| refused(&error))?.is_some())
}

/// Run the signing program at the root of the working directory, as git does. The path of the
/// key and that of the program can be relative to it. The library would run the program in the
/// directory that gitgrs was started in.
fn in_worktree(options: Options, local: &gix::Repository) -> Options {
    let directory = local.workdir().unwrap_or(local.git_dir());
    let directory = local.current_dir().join(directory);
    let arguments = [
        OsString::from("-c"),
        r#"cd "$0" && exec "$@""#.into(),
        directory.into_os_string(),
        options.program,
    ];
    Options {
        program: "sh".into(),
        program_arguments: arguments
            .into_iter()
            .chain(options.program_arguments)
            .collect(),
        ..options
    }
}

fn sign(commit: objs::Commit, options: Options) -> ChangeResult<objs::Commit> {
    commit.sign(options).map_err(|error| refused(&error))
}

/// What the program said about it is what the user needs to know.
fn refused(error: &gix::Error) -> ChangeError {
    let printed = error
        .metadata()
        .filter_map(|values| values.get("stderr"))
        .filter_map(|value| match value {
            MetadataValue::Bytes(bytes) => Some(bytes.to_str_lossy().trim().to_owned()),
            _ => None,
        })
        .find(|printed| !printed.is_empty());
    let causes = || {
        let causes: Vec<String> = error.iter_errors().map(ToString::to_string).collect();
        causes.join(": ")
    };
    ChangeError::Signing(printed.unwrap_or_else(causes))
}
