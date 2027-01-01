use crate::{
    dialog::Question,
    env::Env,
    notice::Notice,
    operation::{self, Outcome},
    user::User,
};
use gitgrs_git::looks_like_repository;
use gitgrs_text::spell_controls;
use gitgrs_worker::Cancel;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};
use tree::delete_repository;

mod tree;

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
        .map(|path| spell_controls(&env.user.abbreviate(path)).into_owned());
    let mut lines: Vec<_> = lines.collect();
    let rest = paths.len().saturating_sub(LISTED);
    if rest > 0 {
        lines.push(format!("and {rest} more"));
    }
    let text = format!(
        "{}\n\nEverything in there goes, commits that were never pushed included. Nothing can \
         bring back what is deleted permanently.",
        lines.join("\n"),
    );
    let title = match paths.len() {
        1 => "Delete the sources of this project?".to_owned(),
        count => format!("Delete the sources of {count} projects?"),
    };
    let same_paths = paths.clone();
    Question::new(title, text)
        .then("Move to trash", move |env| delete(paths, Fate::Trash, env))
        .or_even("Delete permanently", move |env| {
            delete(same_paths, Fate::Deletion, env);
        })
        .ask(env);
}

/// What becomes of the directory of a repository.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Fate {
    Trash,
    Deletion,
}

fn delete(paths: Vec<PathBuf>, fate: Fate, env: &mut Env<'_>) {
    let user = Arc::clone(env.user);
    let title = match fate {
        Fate::Trash => "Moving sources to the trash",
        Fate::Deletion => "Deleting sources",
    };
    operation::start(title, env, move |cancel, progress| {
        progress.set_total(u64::try_from(paths.len()).unwrap_or(u64::MAX));
        let mut deleted = Vec::new();
        let mut failures = Vec::new();
        for path in paths {
            if cancel.is_cancelled() {
                break;
            }
            match remove_sources(&path, fate, &user, cancel) {
                Ok(()) => deleted.push(path),
                Err(error) => failures.push(format!("{}: {error}", spelled(&path))),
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

fn spelled(path: &Path) -> String {
    spell_controls(&path.to_string_lossy()).into_owned()
}

/// Remove a repository with everything in it. One that is gone already is no failure.
fn remove_sources(path: &Path, fate: Fate, user: &User, cancel: &Cancel) -> io::Result<()> {
    if fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        return Ok(());
    }
    // Some keep the home directory itself in a repository.
    let real = fs::canonicalize(path)?;
    let home = fs::canonicalize(&user.home).unwrap_or_else(|_| user.home.clone());
    if home.starts_with(&real) {
        return Err(io::Error::other("it holds the home directory"));
    }
    if !looks_like_repository(path) {
        return Err(io::Error::other("there is no repository any more"));
    }
    if fate == Fate::Trash {
        let trash = user.trash.as_ref();
        let trash = trash.ok_or_else(|| io::Error::other("the home directory is not known"))?;
        return trash.put(path).map_err(io::Error::other);
    }
    if fs::symlink_metadata(path)?.is_symlink() {
        return fs::remove_file(path);
    }
    delete_repository(path, &|| !cancel.is_cancelled())
}

#[cfg(test)]
mod tests;
