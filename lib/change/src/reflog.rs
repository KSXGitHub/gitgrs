//! Writing to the logs of references where the library cannot: it records no
//! move of `HEAD` from one branch to another, and takes no entry out of a log.

use crate::{ChangeError, ChangeResult, refs::LOCK_PATIENCE};
use bstr::{BStr, ByteSlice};
use gitgrs_git::{CommitId, RefName, Repository, Role};
use gix::{ObjectId, actor::Signature, lock, refs::store::WriteReflog};
use std::{
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// Who a log names when the configuration names nobody. Git does not refuse to
/// move a reference for that reason either.
const ANONYMOUS: &str = "unknown";

/// Who the log says changed a reference.
pub(crate) fn author(repository: &Repository) -> ChangeResult<Signature> {
    let configured = repository.signature(Role::Committer)?;
    Ok(configured
        .as_ref()
        .map(Signature::from)
        .unwrap_or_else(|_| Signature {
            name: ANONYMOUS.into(),
            email: ANONYMOUS.into(),
            time: gix::date::Time::now_local_or_utc(),
        }))
}

/// A log holds one entry on each line.
pub(crate) fn one_line(message: &BStr) -> String {
    let words: Vec<_> = message
        .lines()
        .map(ByteSlice::trim)
        .map(ByteSlice::to_str_lossy)
        .filter(|line| !line.is_empty())
        .collect();
    words.join(" ")
}

/// Every byte of the log of a reference, if it has one.
pub(crate) fn read(local: &gix::Repository, name: &RefName) -> ChangeResult<Option<Vec<u8>>> {
    let path = path_of(local, name);
    match fs::read(&path) {
        Ok(log) => Ok(Some(log)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ChangeError::file(path)(error)),
    }
}

fn path_of(local: &gix::Repository, name: &RefName) -> PathBuf {
    let logs = local.common_dir().join("logs");
    logs.join(OsStr::from_bytes(name.as_bstr()))
}

/// Put `content` in the place of the log of a reference.
pub(crate) fn replace(local: &gix::Repository, name: &RefName, content: &[u8]) -> ChangeResult<()> {
    let path = path_of(local, name);
    let permissions = local.refs.shared_repository_permissions;
    let mut lock = lock::File::acquire(&path, LOCK_PATIENCE, None, permissions, None)?;
    lock.write_all(content).map_err(ChangeError::file(&path))?;
    lock.commit()
        .map_err(|error| ChangeError::file(&path)(error.error))?;
    Ok(())
}

/// Delete the log of a reference that does not exist, if it has one.
pub(crate) fn remove(local: &gix::Repository, name: &RefName) {
    // One that cannot be deleted is an error for whoever needs its place.
    let _ = fs::remove_file(path_of(local, name));
}

/// Give `name`, which is at `commit`, the log of the reference that it replaces.
pub(crate) fn inherit(
    local: &gix::Repository,
    name: &RefName,
    mut log: Vec<u8>,
    commit: ObjectId,
    author: &Signature,
    message: &[u8],
) -> ChangeResult<()> {
    write_entry(&mut log, commit, commit, author, message)
        .map_err(ChangeError::file(path_of(local, name)))?;
    replace(local, name, &log)
}

/// Record that `HEAD` left one commit for another.
pub(crate) fn append_to_head(
    local: &gix::Repository,
    author: &Signature,
    from: Option<CommitId>,
    to: CommitId,
    message: &[u8],
) -> ChangeResult<()> {
    let path = local.git_dir().join("logs/HEAD");
    let is_wanted = match local.refs.write_reflog {
        WriteReflog::Disable => path.exists(),
        WriteReflog::Normal | WriteReflog::Always => true,
    };
    if !is_wanted {
        return Ok(());
    }
    let null = || ObjectId::null(to.object_id().kind());
    let from = from.map(CommitId::object_id).unwrap_or_else(null);
    append(&path, from, to.object_id(), author, message).map_err(ChangeError::file(&path))
}

fn write_entry(
    log: &mut Vec<u8>,
    from: ObjectId,
    to: ObjectId,
    author: &Signature,
    message: &[u8],
) -> io::Result<()> {
    write!(log, "{from} {to} ")?;
    author.write_to(log)?;
    log.push(b'\t');
    log.extend_from_slice(message);
    log.push(b'\n');
    Ok(())
}

fn append(
    path: &Path,
    from: ObjectId,
    to: ObjectId,
    author: &Signature,
    message: &[u8],
) -> io::Result<()> {
    let mut line = Vec::new();
    write_entry(&mut line, from, to, author, message)?;
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    // One write, so that two programs cannot mix their entries.
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?
        .write_all(&line)
}
