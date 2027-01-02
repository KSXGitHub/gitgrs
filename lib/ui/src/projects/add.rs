use crate::{
    dialog::Question,
    directory::{Chosen, DirectoryDialog},
    env::{Effect, Env},
    notice::Notice,
    operation::{self, Outcome},
    repository::now,
};
use gitgrs_git::{Repository, looks_like_repository, scan_for_repositories};
use gitgrs_settings::Files;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// Let the user choose a directory to add to the list.
pub(crate) fn choose(env: &mut Env<'_>) {
    DirectoryDialog::new("Add repository", "Add", env.user.home.clone())
        .with_option("Scan for all git repositories from this directory")
        .may_be_new()
        .then(add, env);
}

/// Let the user choose a repository to open in this window.
pub(crate) fn choose_to_open(env: &mut Env<'_>) {
    DirectoryDialog::new("Open repository", "Open", env.user.home.clone())
        .then(|chosen, env| env.emit(Effect::OpenAround(chosen.path)), env);
}

fn add(chosen: Chosen, env: &mut Env<'_>) {
    let Chosen {
        path, is_option_on, ..
    } = chosen;
    if is_option_on {
        return scan(path, env);
    }
    let files = Arc::clone(env.files);
    let shown = env.user.abbreviate(&path);
    let job = env.spawner.spawn(move |_, _| {
        if looks_like_repository(&path) {
            add_to(&files, &path)?;
            return Ok(Outcome::default());
        }
        // Creating a repository within another one is rarely what somebody wants.
        let around = Repository::discover(&path).map(|around| around.location());
        let mut text = format!("There is no git repository in {shown}. Create one there?");
        if let Ok(around) = around {
            let around = around.root().display().to_string();
            text.push_str(&format!(" It will be inside of the repository {around}."));
        }
        Ok(Outcome::then(move |env| ask_to_create(path, text, env)))
    });
    env.emit(Effect::Await(job));
}

fn add_to(files: &Files, path: &Path) -> Result<(), Notice> {
    let repository = Repository::open(path)
        .map_err(|error| Notice::error("Failed to add repository", &error))?;
    let address = repository.address().to_owned();
    files
        .projects
        .update(move |projects| projects.touch(&address, now()));
    Ok(())
}

fn ask_to_create(path: PathBuf, text: String, env: &mut Env<'_>) {
    let create = move |env: &mut Env<'_>| {
        let files = Arc::clone(env.files);
        let job = env.spawner.spawn_writing(move |_, _| {
            Repository::init(&path)
                .map_err(|error| Notice::error("Failed to create repository", &error))?;
            add_to(&files, &path)?;
            Ok(Outcome::default())
        });
        env.emit(Effect::Await(job));
    };
    Question::new("Create new repository", text)
        .then("Create repository", create)
        .ask(env);
}

/// Add every repository below a directory. What was found stays when the user cancels.
pub(crate) fn scan(directory: PathBuf, env: &mut Env<'_>) {
    let files = Arc::clone(env.files);
    let place = env.user.abbreviate(&directory);
    let title = format!("Scanning for repositories in {place}");
    operation::start(title, env, move |cancel, _| {
        let mut found = 0_usize;
        let known = files.projects.get().count();
        scan_for_repositories(directory, cancel, |path| {
            found = found.saturating_add(1);
            // It was never opened, so that it comes after those that were.
            files
                .projects
                .update(move |projects| projects.touch(&path, 0));
        });
        let new = files.projects.get().count().saturating_sub(known);
        Ok(Outcome::done(match found {
            0 => "No repository was found.".to_owned(),
            1 => format!("1 repository was found, {new} of them new."),
            _ => format!("{found} repositories were found, {new} of them new."),
        }))
    });
}
