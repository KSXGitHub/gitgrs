use crate::{
    dialog::Question,
    env::Env,
    notice::Notice,
    operation::{self, Outcome},
};
use gitgrs_git::looks_like_repository;
use gitgrs_worker::Cancel;
use std::{
    fs::{self, DirEntry},
    io,
    path::{Path, PathBuf},
};

/// How many paths a question names before the rest is only counted.
const LISTED: usize = 10;

/// Forget some repositories. Nothing happens to their files.
pub(super) fn forget(paths: Vec<PathBuf>, env: &Env<'_>) {
    env.files.projects.update(move |projects| {
        for path in &paths {
            projects.remove(path);
        }
    });
}

/// Ask whether to delete the directories of some repositories.
pub(super) fn ask_to_delete(paths: Vec<PathBuf>, env: &mut Env<'_>) {
    let lines = paths
        .iter()
        .take(LISTED)
        .map(|path| env.user.abbreviate(path));
    let mut lines: Vec<_> = lines.collect();
    let rest = paths.len().saturating_sub(LISTED);
    if rest > 0 {
        lines.push(format!("and {rest} more"));
    }
    let text = format!(
        "{}\n\nEverything in there is deleted from the disk, commits that were never pushed \
         included. gitgrs has no trash, so nothing can bring it back.",
        lines.join("\n"),
    );
    let title = match paths.len() {
        1 => "Delete the sources of this project?".to_owned(),
        count => format!("Delete the sources of {count} projects?"),
    };
    Question::new(title, text)
        .destructive()
        .then("Delete permanently", move |env| delete(paths, env))
        .ask(env);
}

fn delete(paths: Vec<PathBuf>, env: &mut Env<'_>) {
    let home = env.user.home.clone();
    operation::start("Deleting sources", env, move |cancel, progress| {
        progress.set_total(u64::try_from(paths.len()).unwrap_or(u64::MAX));
        let mut deleted = Vec::new();
        let mut failures = Vec::new();
        for path in paths {
            if cancel.is_cancelled() {
                break;
            }
            match delete_sources(&path, &home, cancel) {
                Ok(()) => deleted.push(path),
                Err(error) => failures.push(format!("{}: {error}", path.display())),
            }
            progress.advance(1);
        }
        let report = move |env: &mut Env<'_>| {
            forget(deleted, env);
            if !failures.is_empty() {
                let reasons = failures.join("\n");
                env.report(Notice::error("Some sources are still there", &reasons));
            }
        };
        Ok(Outcome::then(report))
    });
}

/// Delete a repository with everything in it. One that is gone already is no failure.
fn delete_sources(path: &Path, home: &Path, cancel: &Cancel) -> io::Result<()> {
    if fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        return Ok(());
    }
    // Some keep the home directory itself in a repository.
    let real = fs::canonicalize(path)?;
    let home = fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    if home.starts_with(&real) {
        return Err(io::Error::other("it holds the home directory"));
    }
    if !looks_like_repository(path) {
        return Err(io::Error::other("there is no repository any more"));
    }
    if fs::symlink_metadata(path)?.is_symlink() {
        return fs::remove_file(path);
    }
    delete_directory(path, cancel)
}

/// What is in a directory, the git directory last, so that a repository of which a part
/// cannot be deleted stays one.
fn in_order_of_deletion(path: &Path) -> io::Result<Vec<DirEntry>> {
    let mut entries = fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name() == ".git");
    Ok(entries)
}

fn delete_directory(path: &Path, cancel: &Cancel) -> io::Result<()> {
    for entry in in_order_of_deletion(path)? {
        if cancel.is_cancelled() {
            return Err(io::Error::other("cancelled with a part of it deleted"));
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    fs::remove_dir(path)
}

#[cfg(test)]
mod tests;
