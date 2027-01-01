//! What the menus and the shortcuts do to whole files.

use super::{
    files::{Item, Section},
    lines::{self, LineAction},
    menu::{Request, can_delete, can_discard},
    work::Change,
};
use crate::{
    dialog::Question,
    diff::PickedFile,
    env::{Effect, Env, WindowCommand},
    operation::Outcome,
};
use gitgrs_change::{delete_untracked, discard, record_submodule, stage, unstage};
use gitgrs_git::{CommitId, RepoPath, Repository};
use std::sync::mpsc::Sender;

/// How many files a question names before it counts the rest.
const LISTED: usize = 10;

/// Something that the user has to confirm.
pub(super) struct Doubt {
    pub(super) title: &'static str,
    pub(super) text: String,
    pub(super) confirm: &'static str,
    pub(super) change: Change,
}

impl Doubt {
    /// Ask the user, and hand over the change if the answer is yes.
    pub(super) fn ask(self, confirmed: Sender<Change>, env: &mut Env<'_>) {
        let change = self.change;
        let confirm = move |_: &mut Env<'_>| {
            // Without a receiver, the repository has been closed.
            drop(confirmed.send(change));
        };
        Question::new(self.title, self.text)
            .then(self.confirm, confirm)
            .destructive()
            .ask(env);
    }
}

/// What becomes of a request.
pub(super) enum Answer {
    Do(Change),
    Ask(Doubt),
    /// It is done already.
    Done,
}

fn paths(items: &[&Item]) -> Vec<RepoPath> {
    items.iter().map(|item| item.path.clone()).collect()
}

/// The names of some files, each on its own line.
fn listed(paths: &[RepoPath]) -> String {
    let names = paths.iter().take(LISTED).map(ToString::to_string);
    let mut names: Vec<String> = names.collect();
    match paths.len().saturating_sub(LISTED) {
        0 => {}
        1 => names.push("and one more".to_owned()),
        rest => names.push(format!("and {rest} more")),
    }
    names.join("\n")
}

/// Say what is lost when something is done to some files.
fn warning(one: &str, many: &str, paths: &[RepoPath]) -> String {
    let what = if paths.len() == 1 { one } else { many };
    format!("{what} This cannot be undone.\n\n{}", listed(paths))
}

/// Find out what to do with the chosen files of a section.
pub(super) fn answer(
    request: Request,
    section: Section,
    chosen: &[&Item],
    env: &mut Env<'_>,
) -> Answer {
    let all = paths(chosen);
    let only = |is_right: fn(&Item) -> bool| {
        let right = chosen.iter().filter(|item| is_right(item));
        right.map(|item| item.path.clone()).collect::<Vec<_>>()
    };
    match request {
        Request::Activate if section == Section::Staged => Answer::Do(unstage_files(all)),
        Request::Unstage => Answer::Do(unstage_files(all)),
        Request::Activate | Request::Stage => Answer::Do(stage_files(all)),
        Request::Discard => Answer::Ask(doubt_discard(only(can_discard))),
        Request::Delete => Answer::Ask(doubt_delete(only(can_delete))),
        Request::Edit => Answer::Do(edit(all)),
        Request::CopyPaths => {
            let paths = all.iter().map(RepoPath::as_bstr);
            let paths: Vec<String> = paths.map(ToString::to_string).collect();
            env.emit(Effect::CopyText(paths.join("\n")));
            Answer::Done
        }
        // It needs the repository.
        Request::CreatePatch => Answer::Done,
    }
}

fn stage_files(paths: Vec<RepoPath>) -> Change {
    Change::new("Staging", "Failed to stage", move |repository, cancel| {
        stage(repository, &paths, cancel)?;
        Ok(Outcome::default())
    })
}

fn unstage_files(paths: Vec<RepoPath>) -> Change {
    let run = move |repository: &Repository, cancel: &_| {
        unstage(repository, &paths, cancel)?;
        Ok(Outcome::default())
    };
    Change::new("Unstaging", "Failed to unstage", run)
}

fn doubt_discard(paths: Vec<RepoPath>) -> Doubt {
    Doubt {
        title: "Discard changes",
        text: warning(
            "The unstaged changes of this file will be lost.",
            "The unstaged changes of these files will be lost.",
            &paths,
        ),
        confirm: "Discard",
        change: Change::new(
            "Discarding changes",
            "Failed to discard changes",
            move |repository, cancel| {
                discard(repository, &paths, cancel)?;
                Ok(Outcome::default())
            },
        ),
    }
}

fn doubt_delete(paths: Vec<RepoPath>) -> Doubt {
    Doubt {
        title: if paths.len() == 1 {
            "Delete file"
        } else {
            "Delete files"
        },
        text: warning(
            "This file will be deleted.",
            "These files will be deleted.",
            &paths,
        ),
        confirm: "Delete",
        change: Change::new(
            "Deleting files",
            "Failed to delete files",
            move |repository, cancel| {
                delete_untracked(repository, &paths, cancel)?;
                Ok(Outcome::default())
            },
        ),
    }
}

/// Open each file in the program that the desktop has for it.
fn edit(paths: Vec<RepoPath>) -> Change {
    let run = move |repository: &Repository, _: &_| {
        let work_dir = repository.work_dir()?;
        let mut files = Vec::new();
        for path in paths {
            let file = work_dir.join(path.as_path());
            let metadata = file.metadata();
            metadata.map_err(|source| gitgrs_git::GitError::File {
                path: file.clone(),
                source,
            })?;
            files.push(file);
        }
        Ok(Outcome::then(move |env| {
            for file in files {
                env.command(WindowCommand::OpenFile(file));
            }
        }))
    };
    Change::new("Opening files", "Failed to open", run).harmless()
}

/// Do something with the selected lines.
pub(super) fn change_lines(action: LineAction, files: Vec<PickedFile>) -> Change {
    let (title, failure) = match action {
        LineAction::Stage => ("Staging", "Failed to stage the selection"),
        LineAction::Unstage => ("Unstaging", "Failed to unstage the selection"),
        LineAction::Discard => ("Discarding changes", "Failed to discard the selection"),
    };
    Change::new(title, failure, move |repository, cancel| {
        lines::run(action, &files, repository, cancel)?;
        Ok(Outcome::default())
    })
}

/// Ask whether the selected lines can go.
pub(super) fn doubt_lines(files: Vec<PickedFile>) -> Doubt {
    let paths: Vec<RepoPath> = files
        .iter()
        .filter_map(|file| file.change.path().cloned())
        .collect();
    Doubt {
        title: "Discard selection",
        text: warning(
            "The selected lines of this file will be lost.",
            "The selected lines of these files will be lost.",
            &paths,
        ),
        confirm: "Discard",
        change: change_lines(LineAction::Discard, files),
    }
}

/// Record that a submodule is at a commit, or the same as in the last commit for none.
pub(super) fn record(path: RepoPath, commit: Option<CommitId>) -> Change {
    let run = move |repository: &Repository, cancel: &_| {
        match commit {
            Some(commit) => record_submodule(repository, &path, commit)?,
            None => unstage(repository, &[path], cancel)?,
        }
        Ok(Outcome::default())
    };
    Change::new("Staging", "Failed to stage the submodule", run)
}
