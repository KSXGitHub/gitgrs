use crate::{CommitId, GitResult, Identity, Repository, Signature, TreeId, encoding::decode};
use bstr::{BStr, BString, ByteSlice};
use gix::objs::CommitRef;

/// A commit with everything it says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Commit {
    pub id: CommitId,
    pub tree: TreeId,
    pub parents: Vec<CommitId>,
    pub author: Signature,
    pub committer: Signature,
    /// The name of the encoding that the message was written in, if it says.
    pub encoding: Option<BString>,
    pub message: Message,
}

/// The text of a commit or of a tag.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Message {
    /// The first line.
    pub subject: String,
    /// The rest, without blank lines around it.
    pub body: String,
}

impl Message {
    pub(crate) fn read(bytes: &[u8], encoding: Option<&BStr>) -> Self {
        let text = decode(bytes, encoding).replace("\r\n", "\n");
        let (subject, body) = text
            .trim_start_matches('\n')
            .split_once('\n')
            .unwrap_or((text.trim_start_matches('\n'), ""));
        Self {
            subject: subject.trim_end().to_owned(),
            body: body.trim_matches('\n').trim_end().to_owned(),
        }
    }
}

impl Identity {
    /// The identity with its name as text, if that was not UTF-8 already.
    fn decoded(self, encoding: Option<&BStr>) -> Self {
        match self.name.to_str() {
            Ok(_) => self,
            Err(_) => Self {
                name: decode(&self.name, encoding).into(),
                ..self
            },
        }
    }
}

/// One of the two signatures of `commit`, in text that can be shown.
pub(crate) fn signature(
    raw: gix::Result<gix::actor::SignatureRef<'_>>,
    encoding: Option<&BStr>,
) -> Signature {
    let signature = raw.map(Signature::from).unwrap_or_default();
    Signature {
        identity: signature.identity.decoded(encoding),
        ..signature
    }
}

impl Commit {
    fn read(id: CommitId, commit: &CommitRef<'_>) -> Self {
        Self {
            id,
            tree: commit.tree().into(),
            parents: commit.parents().map(CommitId::from).collect(),
            author: signature(commit.author(), commit.encoding),
            committer: signature(commit.committer(), commit.encoding),
            encoding: commit.encoding.map(BString::from),
            message: Message::read(commit.message, commit.encoding),
        }
    }
}

/// Reads one commit after another.
pub struct CommitReader(gix::Repository);

impl CommitReader {
    /// # Errors
    ///
    /// If the commit cannot be read.
    pub fn read(&self, id: CommitId) -> GitResult<Commit> {
        let commit = self.0.find_commit(id.object_id())?;
        Ok(Commit::read(id, &commit.decode()?))
    }
}

impl Repository {
    /// # Errors
    ///
    /// If the commit cannot be read.
    pub fn commit(&self, id: CommitId) -> GitResult<Commit> {
        self.commit_reader().read(id)
    }

    #[must_use]
    pub fn commit_reader(&self) -> CommitReader {
        CommitReader(self.local())
    }

    /// The commit that `revision` names, in any notation that `git rev-parse` reads.
    pub fn resolve(&self, revision: &BStr) -> GitResult<CommitId> {
        let local = self.local();
        let object = local.rev_parse_single(revision)?.object()?;
        Ok(object.peel_to_commit()?.id.into())
    }
}

#[cfg(test)]
mod tests;
