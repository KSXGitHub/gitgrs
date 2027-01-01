//! Writing changes to a file that somebody else can apply.

use crate::{
    directory::{Chosen, DirectoryDialog},
    disk::{Existing, write_file},
    env::{Effect, Env},
    notice::Notice,
    operation::{self, Outcome},
    repository::Opened,
};
use bstr::BStr;
use gitgrs_change::{ChangeResult, content_id, to_index_content};
use gitgrs_git::{
    Commit, CommitId, FileChange, FileMode, FileVersion, RepoPath, Repository, Source,
};
use gitgrs_patch_file::{PatchFileError, file_name, write_content, write_patch};
use gitgrs_worker::Cancel;
use std::{
    io::{self, Write},
    path::PathBuf,
    sync::Arc,
};

const FAILURE: &str = "The patch could not be written";

/// Ask where to, and write a commit as a patch.
pub(crate) fn save_commit(opened: &Opened, commit: CommitId, env: &mut Env<'_>) {
    let repository = opened.repository.clone();
    let job = env.spawner.spawn(move |_, _| {
        let commit = repository.commit(commit);
        let commit = commit.map_err(|error| Notice::error(FAILURE, &error))?;
        let name = file_name(&commit.message.subject.to_string());
        let source = Patch::Commit(Box::new(commit));
        Ok(Outcome::then(move |env| ask(repository, source, name, env)))
    });
    env.emit(Effect::Await(job));
}

/// Ask where to, and write the changes of some files as a patch.
pub(crate) fn save_changes(
    repository: Repository,
    changes: Vec<Arc<FileChange>>,
    env: &mut Env<'_>,
) {
    let paths = changes.iter().filter_map(|change| change.path());
    let names: Vec<String> = paths
        .map(RepoPath::file_name)
        .map(BStr::to_string)
        .collect();
    let name = match names.as_slice() {
        [name] => format!("{name}.patch"),
        _ => "changes.patch".to_owned(),
    };
    ask(repository, Patch::Files(changes), name, env);
}

/// What a patch is made of.
enum Patch {
    Commit(Box<Commit>),
    Files(Vec<Arc<FileChange>>),
}

fn ask(repository: Repository, patch: Patch, name: String, env: &mut Env<'_>) {
    let start = repository.location().root().to_owned();
    DirectoryDialog::new("Create Patch", "Save", start)
        .for_file(name)
        .then(move |chosen, env| save(repository, patch, chosen, env), env);
}

fn save(repository: Repository, patch: Patch, chosen: Chosen, env: &mut Env<'_>) {
    let Chosen { path, replaces, .. } = chosen;
    let context = env.preferences.diff.text.context_lines.get();
    let shown = env.user.abbreviate(&path);
    let title = format!("Writing {shown}");
    operation::start(title, env, move |cancel, _| {
        let existing = if replaces {
            Existing::Replace
        } else {
            Existing::Keep
        };
        let written = write_file(&path, existing, |output| {
            let written = patch.write(output, &repository, context, cancel);
            written.map_err(io::Error::other)
        });
        match written {
            Ok(()) => Ok(Outcome::done(format!("The patch is in {shown}."))
                .with_offer("Open folder", move |env| open_folder(path, env))),
            Err(_) if cancel.is_cancelled() => Ok(Outcome::default()),
            Err(error) => Err(Notice::error(FAILURE, &format!("{shown}: {error}"))),
        }
    });
}

fn open_folder(file: PathBuf, env: &mut Env<'_>) {
    let mut folder = file;
    folder.pop();
    env.command(crate::WindowCommand::OpenFile(folder));
}

impl Patch {
    fn write(
        &self,
        output: &mut impl Write,
        repository: &Repository,
        context: u32,
        cancel: &Cancel,
    ) -> Result<(), PatchError> {
        match self {
            Self::Commit(commit) => write_patch(output, repository, commit, context, cancel)?,
            Self::Files(changes) => {
                for change in changes {
                    write_change(output, repository, change, context)?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, derive_more::Display, derive_more::Error, derive_more::From)]
enum PatchError {
    Patch(PatchFileError),
    Change(gitgrs_change::ChangeError),
    Write(io::Error),
}

fn write_change(
    output: &mut impl Write,
    repository: &Repository,
    change: &FileChange,
    context: u32,
) -> Result<(), PatchError> {
    let (old, old_bytes) = settle(repository, change.old.as_ref())?;
    let (new, new_bytes) = settle(repository, change.new.as_ref())?;
    let change = FileChange {
        old,
        new,
        ..change.clone()
    };
    write_content(output, &change, (&old_bytes, &new_bytes), context)?;
    Ok(())
}

/// What git would store of a version, and the version as if it had been stored.
fn settle(
    repository: &Repository,
    version: Option<&FileVersion>,
) -> ChangeResult<(Option<FileVersion>, Vec<u8>)> {
    let Some(version) = version else {
        return Ok((None, Vec::new()));
    };
    let bytes = repository.raw_content(version)?;
    if version.source != Source::WorkDir {
        return Ok((Some(version.clone()), bytes));
    }
    let bytes = match version.mode {
        FileMode::Regular | FileMode::Executable => {
            to_index_content(repository, &version.path, &bytes)?
        }
        FileMode::Symlink | FileMode::Submodule => bytes,
    };
    let stored = FileVersion {
        source: Source::Blob(content_id(repository, &bytes)?),
        ..version.clone()
    };
    Ok((Some(stored), bytes))
}

#[cfg(test)]
mod tests;
