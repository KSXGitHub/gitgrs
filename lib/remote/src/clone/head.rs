use super::receive::{Source, remote_name};
use crate::{
    RemoteError, RemoteResult,
    config::{self, Setting},
};
use gix::{
    ObjectId, Repository,
    bstr::{BString, ByteSlice},
    protocol::handshake::Ref,
    refs::{
        FullName, Target,
        transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog},
    },
    remote::fetch::RefMap,
};
use std::fs;

/// What the remote has checked out.
#[derive(Debug, Eq, PartialEq)]
enum RemoteHead {
    Branch {
        name: BString,
        commit: ObjectId,
    },
    Commit(ObjectId),
    /// A branch without any commit.
    Unborn(BString),
    Unknown,
}

const BRANCHES: &str = "refs/heads/";

/// Make the current branch the one that the remote has, and let it follow that.
pub(super) fn follow_remote(
    repository: &mut Repository,
    ref_map: &RefMap,
    source: &Source<'_>,
) -> RemoteResult<()> {
    let edit = Edit {
        reflog: format!("clone: from {}", source.url).into(),
    };
    let remote = remote_name(repository)?;
    let branch = match remote_head(repository, ref_map) {
        RemoteHead::Unknown => match repository.head_name()? {
            Some(name) => name.as_bstr().to_owned(),
            None => return Ok(()),
        },
        RemoteHead::Commit(commit) => {
            repository.edit_reference(edit.point("HEAD", Target::Object(commit))?)?;
            return Ok(());
        }
        RemoteHead::Unborn(name) => {
            edit.follow(repository, "HEAD", &name)?;
            name
        }
        RemoteHead::Branch { name, commit } => {
            edit.follow(repository, "HEAD", &name)?;
            if !source.bare {
                let branch = RefEdit {
                    deref: true,
                    ..edit.point("HEAD", Target::Object(commit))?
                };
                repository.edit_reference(branch)?;
                let short = name.strip_prefix(BRANCHES.as_bytes()).unwrap_or(&name);
                let mut followed = BString::from(format!("refs/remotes/{remote}/"));
                followed.extend_from_slice(short);
                let head = format!("refs/remotes/{remote}/HEAD");
                edit.follow(repository, &head, &followed)?;
            }
            name
        }
    };
    if source.bare {
        return Ok(());
    }
    let short = branch.strip_prefix(BRANCHES.as_bytes()).unwrap_or(&branch);
    let setting = |key, value| Setting {
        section: "branch",
        subsection: Some(short.as_bstr()),
        key,
        value,
    };
    let settings = [
        setting("remote", remote.as_bstr().to_owned()),
        setting("merge", branch.clone()),
    ];
    config::write(repository, settings)
}

struct Edit {
    reflog: BString,
}

impl Edit {
    fn point(&self, name: &str, target: Target) -> RemoteResult<RefEdit> {
        Ok(RefEdit {
            change: Change::Update {
                log: LogChange {
                    mode: RefLog::AndReference,
                    force_create_reflog: false,
                    message: self.reflog.clone(),
                },
                expected: PreviousValue::Any,
                new: target,
            },
            name: FullName::try_from(name).map_err(gix::Error::from_error)?,
            deref: false,
        })
    }

    /// Let the reference `name` stand for `target`.
    fn follow(&self, repository: &Repository, name: &str, target: &BString) -> RemoteResult<()> {
        let full = FullName::try_from(target.clone()).map_err(gix::Error::from_error)?;
        repository.edit_reference(self.point(name, Target::Symbolic(full))?)?;
        if target.to_str().is_err() {
            // The library has written something else for the bytes that are not UTF-8.
            let path = repository.git_dir().join(name);
            fs::write(&path, [b"ref: ", target.as_bytes(), b"\n"].concat())
                .map_err(|source| RemoteError::File { path, source })?;
        }
        Ok(())
    }
}

fn remote_head(repository: &Repository, ref_map: &RefMap) -> RemoteHead {
    let head = ref_map.remote_refs.iter().find_map(|reference| {
        Some(match reference {
            Ref::Symbolic {
                full_ref_name,
                target,
                object,
                ..
            } if full_ref_name == "HEAD" => (Some(target), Some(*object)),
            Ref::Unborn {
                full_ref_name,
                target,
            } if full_ref_name == "HEAD" => (Some(target), None),
            Ref::Direct {
                full_ref_name,
                object,
            } if full_ref_name == "HEAD" => (None, Some(*object)),
            _ => return None,
        })
    });
    let is_branch = |name: &&BString| name.starts_with(BRANCHES.as_bytes());
    let Some((target, commit)) = head else {
        return RemoteHead::Unknown;
    };
    match (target.filter(is_branch), commit) {
        (Some(name), Some(commit)) => RemoteHead::Branch {
            name: name.clone(),
            commit,
        },
        (Some(name), None) => RemoteHead::Unborn(name.clone()),
        (None, Some(commit)) => guess_branch(repository, ref_map, commit),
        (None, None) => RemoteHead::Unknown,
    }
}

/// An old server does not say which branch is checked out, so any branch at the
/// same commit is taken, just as git does.
fn guess_branch(repository: &Repository, ref_map: &RefMap, commit: ObjectId) -> RemoteHead {
    let usual = repository
        .config_snapshot()
        .string("init.defaultBranch")
        .unwrap_or_else(|| "master".into());
    let usual = [usual, "master".into()].map(|name| format!("{BRANCHES}{name}"));
    let mut candidates = ref_map
        .remote_refs
        .iter()
        .filter_map(|reference| match reference {
            Ref::Direct {
                full_ref_name,
                object,
            } if *object == commit && full_ref_name.starts_with(BRANCHES.as_bytes()) => {
                Some(full_ref_name)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    candidates.sort();
    let name = usual
        .iter()
        .find_map(|usual| candidates.iter().find(|name| **name == usual.as_str()))
        .or_else(|| candidates.first());
    name.map(|name| RemoteHead::Branch {
        name: (*name).clone(),
        commit,
    })
    .unwrap_or(RemoteHead::Commit(commit))
}
