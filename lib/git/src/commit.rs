pub(crate) use repair::{repaired, without_parents};

use crate::{CommitId, GitResult, Identity, Repository, Signature, TreeId, encoding::decode};
use bstr::{BStr, BString, ByteSlice};
use gix::objs::CommitRef;

/// A commit with everything it says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Commit {
    pub id: CommitId,
    pub tree: TreeId,
    /// None where the history of a shallow clone ends, as for git, although the commit names
    /// some.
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
    /// The first paragraph, in one line.
    pub subject: String,
    /// The rest, without blank lines around it.
    pub body: String,
}

impl Message {
    pub(crate) fn read(bytes: &[u8], encoding: Option<&BStr>) -> Self {
        let (subject, body) = split_message(bytes);
        let body = decode(body.as_bstr(), encoding).replace("\r\n", "\n");
        Self {
            subject: decode(subject.as_bstr(), encoding),
            body: body.trim_matches('\n').trim_end().to_owned(),
        }
    }
}

/// Split a message where git does: the subject is the first paragraph, whose lines are joined.
pub(crate) fn split_message(message: &[u8]) -> (BString, &[u8]) {
    let is_blank = |line: &&[u8]| line.trim_ascii().is_empty();
    let mut lines = message.lines_with_terminator();
    let paragraph = lines.by_ref().skip_while(is_blank);
    let paragraph = paragraph.take_while(|line| !is_blank(line));
    let subject = bstr::join(" ", paragraph.map(<[u8]>::trim_ascii_end));
    (subject.into(), lines.as_bytes())
}

impl Identity {
    /// The identity with its name as text, if that was not UTF-8 already. Git writes the name as
    /// it is configured, whatever the encoding of the commit.
    fn decoded(self, encoding: Option<&BStr>) -> Self {
        // ISO-2022-JP only has bytes of ASCII, but this one begins every other letter.
        match self.name.to_str() {
            Ok(name) if !name.contains('\x1b') => self,
            _ => Self {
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

/// A commit that can be decoded, even if it has a signature that git would not write.
///
/// # Errors
///
/// If the commit cannot be read.
pub fn find_commit(local: &gix::Repository, id: CommitId) -> GitResult<gix::Commit<'_>> {
    let mut commit = local.find_commit(id.object_id())?;
    if let Some(repaired) = repaired(&commit.data) {
        commit.data = repaired;
    }
    Ok(commit)
}

/// Reads one commit after another.
pub struct CommitReader(gix::Repository);

impl CommitReader {
    /// # Errors
    ///
    /// If the commit cannot be read.
    pub fn read(&self, id: CommitId) -> GitResult<Commit> {
        let commit = find_commit(&self.0, id)?;
        let mut commit = Commit::read(id, &commit.decode()?);
        if !commit.parents.is_empty() && self.is_cut(id)? {
            commit.parents.clear();
        }
        Ok(commit)
    }

    /// Whether the history of a shallow clone ends with the commit.
    fn is_cut(&self, id: CommitId) -> GitResult<bool> {
        let boundary = self.0.shallow_commits()?;
        let found = boundary.map(|boundary| boundary.binary_search(&id.object_id()));
        Ok(found.is_some_and(|found| found.is_ok()))
    }
}

impl Repository {
    /// # Errors
    ///
    /// If the commit cannot be read.
    pub fn commit(&self, id: CommitId) -> GitResult<Commit> {
        self.commit_reader().read(id)
    }

    /// The files of a commit, even if something else that it says cannot be read.
    pub fn tree_of(&self, commit: CommitId) -> GitResult<TreeId> {
        let local = self.local();
        let commit = local.find_commit(commit.object_id())?;
        Ok(commit.tree_id()?.detach().into())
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

mod repair;

#[cfg(test)]
mod tests;
