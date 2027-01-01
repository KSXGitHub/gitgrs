use super::file::FileBlock;
use crate::{
    env::{Effect, Env, WindowCommand},
    widget::context_menu,
};
use egui::{Response, Ui};
use gitgrs_git::{FileChange, RepoPath, Repository};

/// Show the menu of a file.
pub(super) fn show(
    header: &Response,
    file: &mut FileBlock,
    repository: &Repository,
    has_folds: bool,
    env: &mut Env<'_>,
) {
    context_menu(header, |ui| {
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
    let path = change.path().map(RepoPath::as_path);
    let work_dir = repository.work_dir().ok();
    let file = work_dir
        .zip(path)
        .map(|(work_dir, path)| work_dir.join(path));
    if let Some(file) = &file
        && ui.button("Open file").clicked()
    {
        env.command(WindowCommand::OpenFile(file.clone()));
    }
    if let Some(version) = change.new.as_ref().or(change.old.as_ref())
        && ui.button("Open this version").clicked()
    {
        env.emit(Effect::OpenVersion(repository.clone(), version.clone()));
    }
    if let Some(file) = &file
        && ui.button("Open containing folder").clicked()
    {
        env.command(WindowCommand::ShowFile(file.clone()));
    }
    if let Some(path) = file.as_deref().or(path)
        && ui.button("Copy file path").clicked()
    {
        env.emit(Effect::CopyText(path.to_string_lossy().into_owned()));
    }
}
