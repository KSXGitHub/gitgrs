//! Whether this program can work with a repository without misreading or damaging it.

use crate::GitResult;
use bstr::{BString, ByteSlice};
use derive_more::{Display, Error};
use gix::config::Source;

/// Why a repository is left alone. Its configuration says so for that purpose.
#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
pub enum UnsupportedFormat {
    #[display("the repository uses the extension {_0}, which is not supported")]
    #[error(ignore)]
    Extension(String),
    #[display("the repository keeps its refs in the format {_0}, which is not supported")]
    #[error(ignore)]
    RefStorage(BString),
}

/// What gitgrs does as the extension asks, in lower case.
const KNOWN_EXTENSIONS: [&str; 8] = [
    "noop",
    "noop-v1",
    "objectformat",
    "partialclone",
    "preciousobjects",
    "refstorage",
    "relativeworktrees",
    "worktreeconfig",
];

/// # Errors
///
/// If the repository uses what this program does not know, as with git. An extension has no
/// meaning in version 0, and the library refuses every version after 1.
pub fn check_format(local: &gix::Repository) -> GitResult<()> {
    let config = local.config_snapshot();
    let config = config.plumbing();
    let is_local = |meta: &gix::config::file::Metadata| meta.source == Source::Local;
    let text = |key: &str| config.string_filter(key, is_local);
    if let Some(format) = text("extensions.refStorage").filter(|format| format != "files") {
        return Err(UnsupportedFormat::RefStorage(format).into());
    }
    if text("core.repositoryFormatVersion").is_none_or(|version| version.trim() == b"0") {
        return Ok(());
    }
    let sections = config.sections_by_name("extensions").into_iter().flatten();
    let names = sections
        .filter(|section| is_local(section.meta()))
        .flat_map(|section| {
            let names = section.value_names();
            names
                .map(|name| name.to_ascii_lowercase())
                .collect::<Vec<_>>()
        });
    let mut unknown = names.filter(|name| !KNOWN_EXTENSIONS.contains(&name.as_str()));
    match unknown.next() {
        Some(name) => Err(UnsupportedFormat::Extension(name).into()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
