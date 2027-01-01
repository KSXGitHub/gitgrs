use super::file::FileBlock;
use crate::{
    env::{Effect, Env, WindowCommand},
    notice::Notice,
    operation::Outcome,
};
use egui::{Response, Ui};
use gitgrs_git::{FileChange, GitError, Repository};
use std::path::PathBuf;

/// Show the menu of a file.
pub(super) fn show(
    header: &Response,
    file: &mut FileBlock,
    repository: &Repository,
    has_folds: bool,
    env: &mut Env<'_>,
) {
    header.context_menu(|ui| {
        show_places(ui, &file.change, repository, env);
        if has_folds && file.is_open && file.has_text() {
            ui.separator();
            show_folds(ui, file);
        }
    });
}

fn show_folds(ui: &mut Ui, file: &mut FileBlock) {
    for (label, is_open) in [("Fold all", false), ("Unfold all", true)] {
        if ui.button(label).clicked() {
            file.open_folds(is_open);
        }
    }
}

fn show_places(ui: &mut Ui, change: &FileChange, repository: &Repository, env: &mut Env<'_>) {
    if ui.button("Open file").clicked() {
        locate(change, repository, env, |path| {
            Effect::Window(WindowCommand::OpenFile(path))
        });
    }
    if let Some(version) = change.new.as_ref().or(change.old.as_ref())
        && ui.button("Open this version").clicked()
    {
        env.emit(Effect::OpenVersion(repository.clone(), version.clone()));
    }
    if ui.button("Open containing folder").clicked() {
        locate(change, repository, env, |mut path| {
            path.pop();
            Effect::Window(WindowCommand::OpenFile(path))
        });
    }
    if ui.button("Copy file path").clicked() {
        locate(change, repository, env, |path| {
            Effect::CopyText(path.to_string_lossy().into_owned())
        });
    }
}

/// Do something with the place of a file in the working directory.
fn locate(
    change: &FileChange,
    repository: &Repository,
    env: &mut Env<'_>,
    act: fn(PathBuf) -> Effect,
) {
    let Some(path) = change.path().cloned() else {
        return;
    };
    let repository = repository.clone();
    let task = env.spawner.spawn(move |_, _| {
        let failure = |error: GitError| Notice::error("The file could not be found", &error);
        let path = repository.work_dir().map_err(failure)?.join(path.as_path());
        Ok(Outcome::then(move |env| env.emit(act(path))))
    });
    env.emit(Effect::Await(task));
}
