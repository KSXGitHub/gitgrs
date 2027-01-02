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
use gitgrs_change::{ChangeError, Unfinished, abort};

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

/// Whether a commit finishes the operation, and it can be given up here.
fn is_finished_by_commit(unfinished: Unfinished) -> bool {
    matches!(
        unfinished,
        Unfinished::Merge | Unfinished::CherryPick | Unfinished::Revert,
    )
}

fn text(unfinished: Unfinished, files: &Files) -> String {
    let name = name(unfinished);
    let advice = if !is_finished_by_commit(unfinished) {
        "gitgrs cannot finish it, so go on with it in git."
    } else if files.has_conflicts() {
        "Resolve the conflicts, stage the files and commit."
    } else if unfinished != Unfinished::Merge && !files.can_be_stashed() {
        // Git makes no commit without a change either, unless it ends a merge.
        "Nothing of it is left to commit, so abort it."
    } else {
        "Commit to finish it."
    };
    format!("A {name} is in progress. {advice}")
}

/// Say that an operation waits for the user.
pub(super) fn show(
    ui: &mut Ui,
    rect: Rect,
    unfinished: Unfinished,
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
            if is_finished_by_commit(unfinished) && ui.button("Abort").clicked() {
                ask_to_abort(unfinished, opened, env);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(text(unfinished, files)).truncate());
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
