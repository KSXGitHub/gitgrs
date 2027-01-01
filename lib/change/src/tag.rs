use crate::{
    ChangeError, ChangeResult,
    message::tidy_message,
    reflog,
    refs::{delete, edit, target, update},
    rename::{refuse_obstacles, rename_refs},
};
use gitgrs_git::{CommitId, RefName, Repository, Role, TagName};
use gix::{actor::Signature, objs};
use std::collections::BTreeMap;

/// Create a tag at a commit. One with a message is an annotated tag, and it is a
/// lightweight one if the message holds nothing but white space.
pub fn create_tag(
    repository: &Repository,
    tag: &TagName,
    at: CommitId,
    message: &str,
) -> ChangeResult<()> {
    let local = repository.local();
    let name = refuse_taken(&local, tag, |_| false)?;
    let message = tidy_message(message);
    let id = if message.is_empty() {
        at.object_id()
    } else {
        let tagger = repository.signature(Role::Committer)??;
        let object = objs::Tag {
            target: at.object_id(),
            target_kind: objs::Kind::Commit,
            name: tag.as_bstr().to_owned(),
            tagger: Some(Signature::from(&tagger)),
            message: message.into(),
            signature: None,
        };
        local.write_object(&object)?.detach()
    };
    let author = reflog::author(repository)?;
    edit(&local, [update(name, None, id, "")], &author)
}

fn refuse_taken(
    local: &gix::Repository,
    tag: &TagName,
    is_leaving: impl Fn(&RefName) -> bool,
) -> ChangeResult<RefName> {
    let name = tag.ref_name()?;
    if target(local, &name)?.is_some() {
        return Err(ChangeError::TagExists(tag.clone()));
    }
    refuse_obstacles(local, &name, is_leaving)?;
    Ok(name)
}

/// Delete a tag here. The remotes keep theirs.
pub fn delete_tag(repository: &Repository, tag: &TagName) -> ChangeResult<()> {
    let local = repository.local();
    let name = tag.ref_name()?;
    let target = target(&local, &name)?.ok_or_else(|| ChangeError::NoSuchTag(tag.clone()))?;
    edit(&local, [delete(name, target)], &reflog::author(repository)?)
}

/// Rename a tag. An annotated one still carries its old name inside, because that
/// is part of what its id stands for.
pub fn rename_tag(repository: &Repository, from: &TagName, to: &TagName) -> ChangeResult<()> {
    let local = repository.local();
    let old = from.ref_name()?;
    if target(&local, &old)?.is_none() {
        return Err(ChangeError::NoSuchTag(from.clone()));
    }
    let new = refuse_taken(&local, to, |name| *name == old)?;
    let names = BTreeMap::from([(old, new)]);
    rename_refs(&local, &names, &reflog::author(repository)?, "tag")
}

#[cfg(test)]
mod tests;
