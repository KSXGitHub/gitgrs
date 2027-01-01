//! The dialog in which a commit gets its message.

pub(super) use draft::prepare;

use crate::{
    dialog::{Choice, Confirm, Dialog, Exit, Step, show_buttons},
    diff::Summary,
    env::{Effect, Env},
    icon::Icon,
    notice::Notice,
    repository::now,
    theme::Theme,
    widget::icon_button,
};
use author::{AuthorField, OtherAuthor};
use draft::{Draft, amendment};
use editor::Editor;
use egui::{Checkbox, Frame, Key, Label, Margin, Modifiers, RichText, ScrollArea, Spinner, Ui};
use gitgrs_change::{
    CommitRequest, Committed, HookOutcome, Position, Signing, Unfinished, commit, tidy_message,
};
use gitgrs_git::{CommitId, FileChange, Repository};
use gitgrs_settings::MessageLimits;
use gitgrs_worker::{Cancel, JobFailure, Task};
use recall::Recall;
use std::{mem, sync::Arc};

mod author;
mod draft;
mod editor;
mod recall;

const WIDTH: f32 = 680.0;
/// How high the output of a hook gets before it scrolls.
const PROBLEM_HEIGHT: f32 = 110.0;

/// What a commit is made from, which does not change while the dialog is open.
pub(super) struct Setting {
    repository: Repository,
    staged: Vec<Arc<FileChange>>,
    unfinished: Option<Unfinished>,
    has_conflicts: bool,
    /// The commit that was checked out when the dialog opened.
    head: Option<CommitId>,
    /// Whether git would sign the commit.
    signs: bool,
    skips_hooks: bool,
}

pub(super) struct CommitDialog {
    setting: Setting,
    author: AuthorField,
    editor: Editor,
    files: Summary,
    options: Options,
    amending: Amending,
    recall: Recall,
    committing: Option<Task<Committed, Notice>>,
    problem: Option<Notice>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Options {
    amend: bool,
    sign_off: bool,
    sign: bool,
}

/// What belongs to a new commit while the last one is amended.
#[derive(Default)]
struct Amending {
    /// The commit whose message and author the dialog has taken up.
    commit: Option<CommitId>,
    reading: Option<Task<Draft, Notice>>,
    set_aside: Option<(String, AuthorField)>,
}

impl Setting {
    fn can_amend(&self) -> bool {
        let is_refused = matches!(
            self.unfinished,
            Some(Unfinished::Merge | Unfinished::CherryPick),
        );
        self.head.is_some() && !is_refused
    }

    /// Why there can be no commit.
    fn obstacle(&self, amends: bool) -> Option<&'static str> {
        // A merge is worth a commit even if it changes no file.
        let is_empty = self.staged.is_empty() && self.unfinished != Some(Unfinished::Merge);
        if self.has_conflicts {
            Some("Some files still have conflicts. Resolve them and stage the files first.")
        } else if !is_empty || amends {
            None
        } else if self.can_amend() {
            Some("Nothing is staged. Amend the previous commit to change only its message.")
        } else {
            Some("Nothing is staged. Stage some changes first.")
        }
    }
}

impl CommitDialog {
    fn new(setting: Setting, draft: Draft, env: &Env<'_>) -> Self {
        let remembered = env.files.commit.get();
        let files = Summary::new(setting.repository.clone(), setting.staged.clone(), env);
        Self {
            options: Options {
                amend: false,
                sign_off: remembered.sign_off,
                sign: remembered.sign || setting.signs,
            },
            author: AuthorField::new(draft.author, draft.is_dated),
            editor: Editor::new(draft.message),
            problem: draft.problem,
            files,
            amending: Amending::default(),
            recall: Recall::new(env.files.messages.get().texts()),
            committing: None,
            setting,
        }
    }

    fn is_idle(&self) -> bool {
        self.committing.is_none() && self.amending.reading.is_none()
    }

    fn can_commit(&self) -> bool {
        let is_open = self.setting.obstacle(self.options.amend).is_none();
        let has_author = self.author.problem().is_none();
        is_open && has_author && self.is_idle() && !self.editor.text.trim().is_empty()
    }

    /// Take over what the jobs have found. Returns whether the commit was made.
    fn poll(&mut self, env: &mut Env<'_>) -> bool {
        if let Some(result) = self.amending.reading.as_mut().and_then(Task::poll) {
            self.amending.reading = None;
            match result {
                Ok(draft) => self.start_to_amend(draft),
                Err(failure) => {
                    self.options.amend = false;
                    self.problem = Some(explain(failure));
                }
            }
        }
        let Some(committing) = &mut self.committing else {
            return false;
        };
        let is_cancelled = committing.cancel_token().is_cancelled();
        let Some(result) = committing.poll() else {
            return false;
        };
        self.committing = None;
        env.emit(Effect::Reload);
        match result {
            Ok(committed) => {
                if let HookOutcome::Failed(failure) = committed.hook {
                    env.report(Notice::error(
                        "The commit was made, but a hook failed",
                        &failure,
                    ));
                }
                return true;
            }
            Err(_) if is_cancelled => {}
            Err(failure) => self.problem = Some(explain(failure)),
        }
        false
    }

    fn start_to_amend(&mut self, draft: Draft) {
        self.amending.commit = draft.amended;
        let text = mem::replace(&mut self.editor.text, draft.message);
        let amended = AuthorField::new(draft.author, draft.is_dated);
        let author = mem::replace(&mut self.author, amended);
        self.amending.set_aside = Some((text, author));
        self.problem = draft.problem;
    }

    /// React to the check box for amending.
    fn toggle_amend(&mut self, env: &Env<'_>) {
        self.problem = None;
        if self.options.amend {
            let repository = self.setting.repository.clone();
            let job = move |cancel: &Cancel, _: &_| {
                let draft = amendment(&repository, cancel);
                draft.map_err(|error| Notice::error("The last commit could not be read", &error))
            };
            self.amending.reading = Some(env.spawner.spawn_waiting(job));
            return;
        }
        self.amending.reading = None;
        self.amending.commit = None;
        if let Some((text, author)) = self.amending.set_aside.take() {
            self.editor.text = text;
            self.author = author;
        }
    }

    fn commit(&mut self, env: &Env<'_>) {
        let Options { sign_off, sign, .. } = self.options;
        self.problem = None;
        let repository = self.setting.repository.clone();
        let author = self.author.changed();
        let request = CommitRequest {
            message: self.editor.text.clone(),
            position: match self.amending.commit {
                Some(commit) => Position::Replacing(commit),
                None => Position::After(self.setting.head),
            },
            sign_off,
            skip_hooks: self.setting.skips_hooks,
            signing: if sign {
                Signing::Always
            } else {
                Signing::Never
            },
            ..CommitRequest::default()
        };
        self.committing = Some(env.spawner.spawn_waiting(move |cancel, _| {
            let request = CommitRequest {
                author: author.map(OtherAuthor::signature),
                ..request
            };
            let result = commit(&repository, &request, cancel);
            result.map_err(|error| Notice::error("Failed to commit", &error))
        }));
    }

    /// Keep the message for later.
    fn remember(&self, env: &Env<'_>) {
        let text = tidy_message(&self.editor.text);
        if text.is_empty() {
            return;
        }
        let preferences = &env.preferences.commit;
        let limits = MessageLimits {
            count: usize::try_from(preferences.message_count.get()).unwrap_or_default(),
            days: preferences.message_days.get(),
        };
        let now = now();
        let messages = &env.files.messages;
        messages.update(move |messages| messages.remember(&text, now, limits));
    }

    fn show_problem(&self, ui: &mut Ui, theme: &Theme) {
        let obstacle = self.setting.obstacle(self.options.amend);
        let (text, colour) = match (&self.problem, self.author.problem(), obstacle) {
            (Some(problem), ..) => (problem.to_string(), theme.ink.error),
            (None, Some(problem), _) => (problem.to_owned(), theme.ink.error),
            (None, None, Some(obstacle)) => (obstacle.to_owned(), theme.ink.warning),
            (None, None, None) => return,
        };
        let frame = Frame::new()
            .fill(colour.gamma_multiply(0.15))
            .corner_radius(6)
            .inner_margin(Margin::symmetric(10, 8));
        frame.show(ui, |ui| {
            let area = ScrollArea::vertical()
                .id_salt("problem")
                .max_height(PROBLEM_HEIGHT)
                .auto_shrink([false, true]);
            area.show(ui, |ui| {
                let text = RichText::new(text).color(theme.ink.text);
                ui.add(Label::new(text).selectable(true).wrap());
            });
        });
    }

    fn show_options(&mut self, ui: &mut Ui, env: &Env<'_>) {
        let can_amend = self.setting.can_amend();
        let amend = Checkbox::new(&mut self.options.amend, "Amend previous commit");
        if ui.add_enabled(can_amend, amend).changed() {
            self.toggle_amend(env);
        }
        let options = &mut self.options;
        let sign_off = ui.checkbox(&mut options.sign_off, "Add signed-off-by signature");
        let sign = ui.checkbox(&mut options.sign, "Add signature");
        let hint = "Signs with the key that git is configured to use";
        let sign = sign.on_hover_text(hint);
        if sign_off.changed() {
            let sign_off = options.sign_off;
            let files = &env.files.commit;
            files.update(move |state| state.sign_off = sign_off);
        }
        if sign.changed() {
            let sign = options.sign;
            env.files.commit.update(move |state| state.sign = sign);
        }
    }

    /// Draw the buttons for earlier messages, and react to the keys that do the same.
    fn show_recall(&mut self, ui: &mut Ui, theme: &Theme) {
        let is_idle = self.is_idle();
        let text = &mut self.editor.text;
        let recall = &mut self.recall;
        let mut button = |icon, name, is_possible: bool, key| {
            let is_possible = is_possible && is_idle;
            let button = ui.add_enabled_ui(is_possible, |ui| icon_button(ui, icon, name, theme));
            let is_pressed = ui.input_mut(|input| input.consume_key(Modifiers::ALT, key));
            is_possible && (button.inner.clicked() || is_pressed)
        };
        if button(
            Icon::Up,
            "Previous message",
            recall.has_older(),
            Key::PageUp,
        ) {
            recall.show_older(text);
        }
        if button(
            Icon::Down,
            "Next message",
            recall.has_newer(),
            Key::PageDown,
        ) {
            recall.show_newer(text);
        }
    }

    fn show_bottom(&mut self, ui: &mut Ui, env: &Env<'_>) -> Option<Choice> {
        let confirm = Confirm {
            label: "Commit",
            is_enabled: self.can_commit(),
            is_destructive: false,
        };
        ui.horizontal(|ui| {
            self.show_recall(ui, env.theme);
            if self.committing.is_some() {
                ui.add(Spinner::new().size(16.0));
                ui.label("Committing…");
            }
            show_buttons(ui, env, confirm)
        })
        .inner
    }

    /// Stop the commit that is being made, or leave the dialog if there is none.
    fn cancel(&mut self, env: &Env<'_>) -> Step {
        if let Some(committing) = &self.committing {
            committing.cancel();
            return Step::Stay;
        }
        self.remember(env);
        Step::Close
    }
}

fn explain(failure: JobFailure<Notice>) -> Notice {
    match failure {
        JobFailure::Failed(notice) => notice,
        failure => Notice::error("Something in gitgrs went wrong", &failure),
    }
}

impl Dialog for CommitDialog {
    fn title(&self) -> String {
        "Commit".to_owned()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(WIDTH);
        if self.poll(env) {
            self.remember(env);
            return Step::Close;
        }
        let shortcut =
            |input: &mut egui::InputState| input.consume_key(Modifiers::COMMAND, Key::Enter);
        let is_entered = ui.input_mut(shortcut);
        let is_idle = self.is_idle();
        ui.add_enabled_ui(is_idle, |ui| {
            self.author.show(ui, env);
            self.show_problem(ui, env.theme);
            self.editor.show(ui, env);
            if !self.files.is_empty() {
                ui.scope(|ui| self.files.show(ui, env.theme));
            }
        });
        ui.add_enabled_ui(self.committing.is_none(), |ui| self.show_options(ui, env));
        let clicked = self.show_bottom(ui, env);
        let is_entered = is_entered && self.can_commit();
        match clicked.or(is_entered.then_some(Choice::Confirm)) {
            None => {}
            Some(Choice::Cancel) => return self.cancel(env),
            Some(Choice::Confirm) => self.commit(env),
        }
        Step::Stay
    }

    fn leave(&mut self, by: Exit, env: &mut Env<'_>) -> Step {
        match by {
            Exit::Escape => self.cancel(env),
            // It happens by mistake, and would take the message away.
            Exit::ClickBeside => Step::Stay,
        }
    }
}

#[cfg(test)]
mod tests;
