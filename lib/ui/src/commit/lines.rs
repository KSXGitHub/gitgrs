//! Staging, unstaging and discarding selected lines.

use crate::diff::PickedFile;
use gitgrs_change::{
    ChangeError, ChangeResult, content_id, stage, to_worktree_content, unstage,
    write_index_content, write_worktree_content,
};
use gitgrs_git::{
    BlobId, FileMode, FileVersion, GitError, GitResult, RepoPath, Repository, Source,
};
use gitgrs_worker::Cancel;
use std::{fs, os::unix::fs::PermissionsExt, slice::from_ref};

/// What to do with the selected lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LineAction {
    Stage,
    Unstage,
    Discard,
}

/// Do it to one file after another.
pub(super) fn run(
    action: LineAction,
    files: &[PickedFile],
    repository: &Repository,
    cancel: &Cancel,
) -> ChangeResult<()> {
    for file in files {
        if cancel.is_cancelled() {
            return Err(ChangeError::Cancelled);
        }
        let path = file.change.path().cloned().unwrap_or_default();
        check_unmoved(action, file, &path, repository)?;
        match action {
            LineAction::Stage => stage_lines(file, &path, repository, cancel)?,
            LineAction::Unstage => unstage_lines(file, &path, repository, cancel)?,
            LineAction::Discard => discard_lines(file, &path, repository)?,
        }
    }
    Ok(())
}

/// Refuse to go on with lines of a file that is another one by now.
fn check_unmoved(
    action: LineAction,
    file: &PickedFile,
    path: &RepoPath,
    repository: &Repository,
) -> ChangeResult<()> {
    let (old, new) = repository.content_reader()?.read(&file.change)?;
    // The reader does not look for a file that was deleted.
    let is_deletion = action == LineAction::Stage && file.change.new.is_none();
    let is_back = is_deletion && is_present(repository, path)?;
    if file.is_current(&old, &new) && !is_back {
        Ok(())
    } else {
        Err(ChangeError::ContentMoved(path.clone()))
    }
}

fn is_present(repository: &Repository, path: &RepoPath) -> GitResult<bool> {
    let path = repository.work_dir()?.join(path.as_path());
    Ok(path.symlink_metadata().is_ok())
}

fn blob_of(version: Option<&FileVersion>) -> Option<BlobId> {
    match version?.source {
        Source::Blob(blob) => Some(blob),
        Source::Commit(_) | Source::WorkDir => None,
    }
}

fn stage_lines(
    file: &PickedFile,
    path: &RepoPath,
    repository: &Repository,
    cancel: &Cancel,
) -> ChangeResult<()> {
    let (old, new) = (file.change.old.as_ref(), file.change.new.as_ref());
    let bytes = file.applied();
    if new.is_none() && bytes.is_empty() {
        return stage(repository, from_ref(path), cancel);
    }
    let mode = match (old, new) {
        (Some(old), _) => old.mode,
        (None, Some(new)) => mode_of_untracked(repository, new)?,
        (None, None) => FileMode::Regular,
    };
    write_index_content(repository, path, blob_of(old), &bytes, mode)?;
    Ok(())
}

/// The mode that staging the whole file would give it.
fn mode_of_untracked(repository: &Repository, file: &FileVersion) -> ChangeResult<FileMode> {
    let is_mode_known = repository.config_flag("core.fileMode").unwrap_or(true);
    if file.mode != FileMode::Regular || !is_mode_known {
        return Ok(file.mode);
    }
    let path = repository.work_dir()?.join(file.path.as_path());
    let metadata = fs::symlink_metadata(&path).map_err(|source| GitError::File { path, source })?;
    let is_executable = metadata.permissions().mode() & 0o100 != 0;
    Ok(if is_executable {
        FileMode::Executable
    } else {
        FileMode::Regular
    })
}

fn unstage_lines(
    file: &PickedFile,
    path: &RepoPath,
    repository: &Repository,
    cancel: &Cancel,
) -> ChangeResult<()> {
    let (old, new) = (file.change.old.as_ref(), file.change.new.as_ref());
    let bytes = file.undone();
    if old.is_none() && bytes.is_empty() {
        return unstage(repository, from_ref(path), cancel);
    }
    let mode = new.or(old).map(|version| version.mode);
    let mode = mode.unwrap_or(FileMode::Regular);
    write_index_content(repository, path, blob_of(new), &bytes, mode)?;
    Ok(())
}

fn discard_lines(file: &PickedFile, path: &RepoPath, repository: &Repository) -> ChangeResult<()> {
    let raw = match &file.change.new {
        Some(version) => Some(repository.raw_content(version)?),
        None => None,
    };
    let expected = match &raw {
        Some(raw) => Some(content_id(repository, raw)?),
        None => None,
    };
    let undone = file.undone();
    // Where the filters change nothing, they would only touch lines that are to stay.
    let is_plain = raw.as_deref().is_some_and(|raw| file.holds_new(raw));
    let bytes = if is_plain {
        undone
    } else {
        to_worktree_content(repository, path, &undone)?
    };
    write_worktree_content(repository, path, expected, &bytes)
}
