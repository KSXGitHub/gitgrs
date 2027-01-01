//! The files of symbolic references, which the library cannot write for every name.

use crate::{GitError, GitResult, RefName};
use bstr::ByteSlice;
use gix::lock::{self, acquire::Fail};
use std::{ffi::OsStr, io::Write, os::unix::ffi::OsStrExt};

/// What the file of a symbolic reference says that stands for `target`.
#[must_use]
pub fn pointer_to(target: &RefName) -> Vec<u8> {
    [b"ref: ", target.as_bstr().as_bytes(), b"\n"].concat()
}

/// Write the file of a symbolic reference again that the library has written.
///
/// The library replaces every byte of `target` that is not UTF-8, so that the reference stands
/// for another one. Nothing happens if there is no such byte.
pub fn mend_symbolic_ref(
    local: &gix::Repository,
    name: &RefName,
    target: &RefName,
) -> GitResult<()> {
    if target.as_bstr().to_str().is_ok() {
        return Ok(());
    }
    let path = local.common_dir().join(OsStr::from_bytes(name.as_bstr()));
    let permissions = local.refs.shared_repository_permissions;
    let lock = lock::File::acquire(&path, Fail::Immediately, None, permissions, None);
    let mut lock = lock.map_err(gix::Error::from_error)?;
    let failed = |source| GitError::File {
        path: path.clone(),
        source,
    };
    lock.write_all(&pointer_to(target)).map_err(failed)?;
    lock.commit().map_err(|error| failed(error.error))?;
    Ok(())
}

#[cfg(test)]
mod tests;
