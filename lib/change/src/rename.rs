//! Giving references other names, along with their logs.

use crate::{
    ChangeError, ChangeResult, Unrestored, reflog,
    refs::{delete, edit, target},
};
use bstr::{BStr, ByteSlice};
use gitgrs_git::{RefName, mend_symbolic_ref};
use gix::{
    actor::Signature,
    path::RelativePath,
    refs::{
        Target,
        transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog},
    },
};
use std::collections::BTreeMap;

struct Move {
    from: RefName,
    to: RefName,
    old: Target,
    new: Target,
    /// What `from` has for a log.
    log: Option<Vec<u8>>,
}

impl Move {
    /// The entry of a log, in which a name may not be UTF-8.
    fn message(&self, verb: &str) -> Vec<u8> {
        let verb = format!("{verb}: renamed ");
        let (from, to) = (self.from.as_bstr(), self.to.as_bstr());
        [verb.as_bytes(), from, b" to ", to].concat()
    }
}

/// Rename references at once. `verb` starts the entry that their logs get.
pub(crate) fn rename_refs(
    local: &gix::Repository,
    names: &BTreeMap<RefName, RefName>,
    author: &Signature,
    verb: &str,
) -> ChangeResult<()> {
    let mut moves = Vec::new();
    for (from, to) in names {
        refuse_obstacles(local, to, |existing| names.contains_key(existing))?;
        if let Some(old) = target(local, from)? {
            moves.push(Move {
                from: from.clone(),
                to: to.clone(),
                new: renamed_target(&old, names),
                old,
                log: reflog::read(local, from)?,
            });
        }
    }
    let deletions: Vec<RefEdit> = moves
        .iter()
        .map(|change| delete(change.from.clone(), change.old.clone()))
        .collect();
    let creations: Vec<RefEdit> = moves
        .iter()
        .map(|change| create(change.to.clone(), change.new.clone(), change.message(verb)))
        .collect();
    if names.values().any(|to| is_nested(to, names)) {
        // A file cannot be replaced by a directory in one step.
        edit(local, deletions, author)?;
        edit(local, creations, author).map_err(|cause| match take_back(local, &moves, author) {
            Ok(()) => cause,
            Err(source) => cause.with_unrestored(vec![Unrestored {
                path: local.common_dir().to_owned(),
                kept_as: None,
                source: Box::new(source),
            }]),
        })?;
    } else {
        edit(local, deletions.into_iter().chain(creations), author)?;
    }
    for change in &moves {
        mend(local, &change.to, &change.new)?;
        if let (Some(log), Target::Object(id)) = (&change.log, &change.new) {
            let message = change.message(verb);
            reflog::inherit(local, &change.to, log.clone(), *id, author, &message)?;
        }
    }
    Ok(())
}

/// Give deleted references their old names and logs back, after some of them may have
/// got the new ones.
fn take_back(local: &gix::Repository, moves: &[Move], author: &Signature) -> ChangeResult<()> {
    for change in moves {
        if target(local, &change.to)?.as_ref() == Some(&change.new) {
            let deletion = delete(change.to.clone(), change.new.clone());
            edit(local, [deletion], author)?;
        }
        // A reference that could not be created has a log already, whose file can take
        // the place of a directory.
        reflog::remove(local, &change.to);
    }
    let restorations = moves
        .iter()
        .map(|change| create(change.from.clone(), change.old.clone(), Vec::new()));
    edit(local, restorations, author)?;
    for change in moves {
        mend(local, &change.from, &change.old)?;
    }
    moves
        .iter()
        .filter_map(|change| Some((&change.from, change.log.as_ref()?)))
        .try_for_each(|(name, log)| reflog::replace(local, name, log))
}

/// A symbolic reference to one that is renamed has to follow it.
fn renamed_target(old: &Target, names: &BTreeMap<RefName, RefName>) -> Target {
    match old {
        Target::Object(id) => Target::Object(*id),
        Target::Symbolic(name) => {
            let name = RefName::from(name.as_ref());
            Target::Symbolic(names.get(&name).unwrap_or(&name).clone().into())
        }
    }
}

/// Write a symbolic reference again that the library cannot write.
fn mend(local: &gix::Repository, name: &RefName, target: &Target) -> ChangeResult<()> {
    match target {
        Target::Object(_) => Ok(()),
        Target::Symbolic(target) => {
            let target = RefName::from(target.as_ref());
            mend_symbolic_ref(local, name, &target).map_err(ChangeError::Git)
        }
    }
}

fn create(name: RefName, new: Target, message: Vec<u8>) -> RefEdit {
    RefEdit {
        change: Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: message.into(),
            },
            expected: PreviousValue::MustNotExist,
            new,
        },
        name: name.into(),
        deref: false,
    }
}

fn is_below(name: &RefName, directory: &RefName) -> bool {
    name.as_bstr()
        .strip_prefix(directory.as_bstr().as_bytes())
        .is_some_and(|rest| rest.starts_with(b"/"))
}

fn is_nested(to: &RefName, names: &BTreeMap<RefName, RefName>) -> bool {
    names
        .keys()
        .any(|from| is_below(to, from) || is_below(from, to))
}

/// Refuse a name that is taken, or that needs the place of another reference.
/// References that `is_leaving` holds for do not count.
pub(crate) fn refuse_obstacles(
    local: &gix::Repository,
    wanted: &RefName,
    is_leaving: impl Fn(&RefName) -> bool,
) -> ChangeResult<()> {
    let refused = |existing: RefName| ChangeError::RefInTheWay {
        wanted: wanted.clone(),
        existing,
    };
    let mut names: Vec<RefName> = vec![wanted.clone()];
    let full = wanted.as_bstr();
    let directories = full.find_iter("/").filter_map(|end| full.get(..end));
    // `refs` and `refs/heads` are not names of references.
    names.extend(directories.skip(2).map(RefName::new).filter_map(Result::ok));
    for name in names {
        if !is_leaving(&name) && target(local, &name)?.is_some() {
            return Err(refused(name));
        }
    }
    let mut prefix = full.to_owned();
    prefix.push(b'/');
    let below = references_below(local, prefix.as_bstr())?;
    let mut existing = below.into_iter().filter_map(Result::ok);
    match existing.find(|name| !is_leaving(name)) {
        Some(existing) => Err(refused(existing)),
        None => Ok(()),
    }
}

/// The references whose names start with `prefix`, which ends in a slash.
///
/// The library takes a prefix for a path, and refuses one that is no path on Windows, such as
/// `refs/heads/aux/`. So it gets the longest part that it takes.
pub(crate) fn references_below(
    local: &gix::Repository,
    prefix: &BStr,
) -> ChangeResult<Vec<gix::Result<RefName>>> {
    let accepted = prefix
        .rfind_iter("/")
        .filter_map(|slash| prefix.get(..=slash))
        .map(BStr::new)
        .find(|directory| <&RelativePath>::try_from(*directory).is_ok())
        .unwrap_or_default();
    let references = local.references()?;
    let references = references.prefixed(accepted)?;
    Ok(references
        .map(|reference| reference.map(|reference| RefName::from(reference.name())))
        .filter(|name| match name {
            Ok(name) => name.as_bstr().starts_with(prefix),
            Err(_) => true,
        })
        .collect())
}
