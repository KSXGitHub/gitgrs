//! A commit as a file that `git am` applies.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use file::{write_change, write_content};
pub use file_name::file_name;

use derive_more::{Display, Error, From};
use file::FilePatch;
use gitgrs_git::{Commit, GitError, Repository};
use gitgrs_worker::Cancel;
use stat::Stat;
use std::io::{self, Write};

mod binary;
mod file;
mod file_name;
mod mail;
mod path;
mod stat;

#[derive(Debug, Display, Error, From)]
pub enum PatchFileError {
    Repository(GitError),
    Write(io::Error),
}

/// Write what `commit` changed since its first parent, with `context` unchanged lines
/// around each change, or one where that is none, because `git am` needs it.
///
/// # Errors
///
/// If the repository cannot be read, `output` fails, or the job is cancelled.
pub fn write_patch(
    output: &mut impl Write,
    repository: &Repository,
    commit: &Commit,
    context: u32,
    cancel: &Cancel,
) -> Result<(), PatchFileError> {
    let old = match commit.parents.first() {
        Some(parent) => repository.commit(*parent)?.tree,
        None => repository.empty_tree(),
    };
    let changes = repository.tree_changes(old, commit.tree, cancel)?;
    let mut files = Vec::with_capacity(changes.len());
    for change in changes.iter().flat_map(file::separate) {
        if cancel.is_cancelled() {
            return Err(GitError::Cancelled.into());
        }
        files.push(FilePatch::read(repository, change)?);
    }
    mail::write_header(output, commit)?;
    Stat::of(&files).write(output)?;
    for file in &files {
        file.write(output, context.max(1))?;
    }
    writeln!(output, "-- \ngitgrs {}\n", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
