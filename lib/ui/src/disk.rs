//! Writing files of the user.

use std::{
    fs::{self, File, Permissions},
    io::{self, BufWriter, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};
use tempfile::Builder;

/// What to do with a file that is there already.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Existing {
    Keep,
    Replace,
}

/// Write a file whole or not at all. Its directory has to be there.
pub(crate) fn write_file(
    file: &Path,
    existing: Existing,
    write: impl FnOnce(&mut BufWriter<&mut File>) -> io::Result<()>,
) -> io::Result<()> {
    // A file that is a link stays one.
    let target = match existing {
        Existing::Keep => file.to_owned(),
        Existing::Replace => fs::canonicalize(file).unwrap_or_else(|_| file.to_owned()),
    };
    let known = fs::metadata(&target).map(|metadata| metadata.permissions());
    let mut builder = Builder::new();
    // What the user lets others do with a new file is taken from this by the system.
    builder.permissions(known.unwrap_or(Permissions::from_mode(0o666)));
    let directory = target.parent().unwrap_or(Path::new("/"));
    let mut new = builder.prefix(".gitgrs-").tempfile_in(directory)?;
    let mut output = BufWriter::new(new.as_file_mut());
    write(&mut output)?;
    output.flush()?;
    drop(output);
    match existing {
        Existing::Keep => new.persist_noclobber(target)?,
        Existing::Replace => new.persist(target)?,
    };
    Ok(())
}

#[cfg(test)]
mod tests;
