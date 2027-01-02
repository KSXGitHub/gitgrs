use super::files::Files;
use crate::{
    dialog::Question,
    env::Env,
    icon::Icon,
    notice::Notice,
    operation::{self, Outcome},
    repository::Opened,
    widget::inside,
};
use egui::{Align, Label, Layout, Rect, Sense, Ui, vec2};
use gitgrs_change::{ChangeError, Unfinished, abort, is_in_series, unfinished};
use gitgrs_git::Repository;

pub(super) const HEIGHT: f32 = 46.0;

/// How the operation is called in a sentence.
fn name(unfinished: Unfinished) -> &'static str {
    match unfinished {
        Unfinished::Merge => "merge",
        Unfinished::CherryPick => "cherry-pick",
        Unfinished::Revert => "revert",
        Unfinished::Rebase => "rebase",
        Unfinished::Patches => "series of patches",
        Unfinished::Bisection => "bisection",
    }
}

/// An operation that waits for the user.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Waiting {
    pub(super) operation: Unfinished,
    /// The command of git that leaves it out and goes on with the next one, if it is one of a
    /// series. Only git can end a series.
    pub(super) skip: Option<&'static str>,
}

impl Waiting {
    pub(super) fn read(repository: &Repository) -> Option<Self> {
        let operation = unfinished(repository)?;
        let skip = match operation {
            Unfinished::CherryPick => Some("git cherry-pick --skip"),
            Unfinished::Revert => Some("git revert --skip"),
            _ => None,
        };
        Some(Self {
            operation,
            skip: skip.filter(|_| is_in_series(repository)),
        })
    }

    fn is_finished_by_commit(self) -> bool {
        matches!(
            self.operation,
            Unfinished::Merge | Unfinished::CherryPick | Unfinished::Revert,
        )
    }

    fn can_be_aborted(self) -> bool {
        self.is_finished_by_commit() && self.skip.is_none()
    }

    fn text(self, files: &Files) -> String {
        let name = name(self.operation);
        // Git makes no commit without a change either, unless it ends a merge.
        let is_empty = self.operation != Unfinished::Merge && !files.can_be_stashed();
        let advice = if !self.is_finished_by_commit() {
            "gitgrs cannot finish it, so go on with it in git."
        } else if files.has_conflicts() {
            "Resolve the conflicts, stage the files and commit."
        } else if !is_empty {
            "Commit to finish it."
        } else if let Some(skip) = self.skip {
            return format!(
                "A {name} is in progress. Nothing of it is left to commit, so go on with the series \
                 in git: {skip}",
            );
        } else {
            "Nothing of it is left to commit, so abort it."
        };
        format!("A {name} is in progress. {advice}")
    }
}

/// Say that an operation waits for the user.
pub(super) fn show(
    ui: &mut Ui,
    rect: Rect,
    waiting: Waiting,
    files: &Files,
    opened: &Opened,
    env: &mut Env<'_>,
) {
    let colour = env.theme.ink.warning;
    ui.painter()
        .rect_filled(rect, 0.0, colour.gamma_multiply(0.15));
    let mut strip = inside(ui, rect.shrink2(vec2(12.0, 8.0)));
    strip.horizontal_centered(|ui| {
        let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        Icon::Info.paint(ui.painter(), icon, colour);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if waiting.can_be_aborted() && ui.button("Abort").clicked() {
                ask_to_abort(waiting.operation, opened, env);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(waiting.text(files)).truncate());
            });
        });
    });
}

fn ask_to_abort(unfinished: Unfinished, opened: &Opened, env: &mut Env<'_>) {
    let repository = opened.repository.clone();
    let name = name(unfinished);
    let title = format!("Abort the {name}");
    let text = "What is staged and every conflict that was resolved will be lost.";
    let question = Question::new(title.clone(), text);
    let run = move |env: &mut Env<'_>| {
        operation::start(title, env, move |cancel, _| {
            match abort(&repository, cancel) {
                Ok(_) => Ok(Outcome::done(format!("The {name} is aborted."))),
                Err(ChangeError::Cancelled) => Ok(Outcome::default()),
                Err(error) => Err(Notice::error(format!("Failed to abort the {name}"), &error)),
            }
        });
    };
    question.then("Abort", run).destructive().ask(env);
}

#[cfg(test)]
mod tests;
