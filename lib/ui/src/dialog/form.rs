use super::{Choice, Confirm, Dialog, Step, focus_once, show_buttons, show_problem};
use crate::{
    bidi::line_field,
    env::{Effect, Env},
    notice::Notice,
    operation::Outcome,
    widget::select_whole,
};
use egui::{Id, Key, Label, Memory, Response, RichText, TextEdit, Ui};
use gitgrs_text::spell_controls;
use gitgrs_worker::{JobFailure, Task};
use std::sync::LazyLock;

/// The id of the field that has the focus when a form opens.
pub(crate) static FIRST_FIELD: LazyLock<Id> = LazyLock::new(|| Id::unique("first field"));

/// The id of the field for a password.
pub(crate) static SECRET_FIELD: LazyLock<Id> = LazyLock::new(|| Id::unique("secret"));

/// Whether a form can be sent.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Readiness {
    Ready,
    /// Something has to be filled in.
    Incomplete,
    /// Something is wrong, and this is what.
    Invalid(String),
}

/// Fields to fill in, and what to do with them.
pub(crate) trait Form {
    fn title(&self) -> String;

    /// What the button says.
    fn confirm(&self) -> &'static str;

    fn is_destructive(&self) -> bool {
        false
    }

    /// Draw the fields. Returns whether Enter was pressed in one of them.
    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> bool;

    fn readiness(&self) -> Readiness;

    /// Do what the form is for. It stays until the job succeeds, or closes at once if there
    /// is none.
    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>>;
}

pub(crate) struct FormDialog<Fields> {
    fields: Fields,
    is_new: bool,
    job: Option<Task<Outcome, Notice>>,
    /// What had the focus when the job began. Nothing that is disabled keeps it.
    focused: Option<Id>,
    problem: Option<Notice>,
}

impl<Fields: Form + 'static> FormDialog<Fields> {
    pub(crate) fn open(fields: Fields, env: &mut Env<'_>) {
        env.emit(Effect::Show(Box::new(Self {
            fields,
            is_new: true,
            job: None,
            focused: None,
            problem: None,
        })));
    }
}

impl<Fields: Form> FormDialog<Fields> {
    /// Take over the result of the job. Returns whether it succeeded.
    fn poll(&mut self, env: &mut Env<'_>) -> bool {
        let Some(result) = self.job.as_mut().and_then(Task::poll) else {
            return false;
        };
        self.job = None;
        env.emit(Effect::Reload);
        match result {
            Ok(outcome) => {
                if let Some(sequel) = outcome.sequel {
                    sequel(env);
                }
                return true;
            }
            Err(JobFailure::Failed(notice)) => self.problem = Some(notice),
            Err(failure) => {
                self.problem = Some(Notice::error("Something in gitgrs went wrong", &failure))
            }
        }
        false
    }

    /// Returns whether Enter was pressed in a field.
    fn show_fields(&mut self, ui: &mut Ui, env: &mut Env<'_>, is_idle: bool) -> bool {
        focus_once(ui, &mut self.is_new, *FIRST_FIELD);
        let focused = self.focused.take_if(|_| is_idle);
        let edited = focused.and_then(|field| {
            ui.memory_mut(|memory| memory.request_focus(field));
            Some((field, TextEdit::load_state(ui.ctx(), field)?))
        });
        let fields = ui.add_enabled_ui(is_idle, |ui| self.fields.show(ui, env));
        if let Some((field, state)) = edited {
            // The user goes on where the job interrupted them, and not with everything selected.
            state.store(ui.ctx(), field);
        }
        fields.inner
    }
}

impl<Fields: Form> Dialog for FormDialog<Fields> {
    fn title(&self) -> String {
        self.fields.title()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        if self.poll(env) {
            return Step::Close;
        }
        let is_idle = self.job.is_none();
        let is_entered = self.show_fields(ui, env, is_idle);
        let readiness = self.fields.readiness();
        match (&readiness, &self.problem) {
            (Readiness::Invalid(reason), _) => {
                let text = RichText::new(spell_controls(reason)).color(env.theme.ink.error);
                ui.add(Label::new(text).wrap());
            }
            (_, Some(problem)) => show_problem(ui, env, problem),
            _ => {}
        }
        let is_ready = readiness == Readiness::Ready && is_idle;
        let confirm = Confirm {
            label: self.fields.confirm(),
            is_enabled: is_ready,
            is_destructive: self.fields.is_destructive(),
        };
        let is_entered = is_entered && is_ready && !confirm.is_destructive;
        let clicked = show_buttons(ui, env, confirm);
        match clicked.or(is_entered.then_some(Choice::Confirm)) {
            None => Step::Stay,
            Some(Choice::Cancel) => Step::Close,
            Some(Choice::Confirm) => {
                self.problem = None;
                self.focused = ui.memory(Memory::focused);
                self.job = self.fields.submit(env);
                if self.job.is_some() {
                    Step::Stay
                } else {
                    Step::Close
                }
            }
        }
    }
}

/// Select everything in a field that gets the focus in another way than by the pointer.
pub(crate) fn select_on_arrival(ui: &Ui, field: &Response, text: &str) {
    let is_pointed_at = ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
    if field.gained_focus() && !is_pointed_at {
        select_whole(ui, field.id, text);
    }
}

/// Draw a field for one line of text under its label. Returns whether Enter was pressed in
/// it.
pub(crate) fn text_field(ui: &mut Ui, label: &str, text: &mut String, id: Id) -> bool {
    let label = ui.label(label);
    let response = line_field(ui, text, id, |field| field.desired_width(f32::INFINITY));
    let response = response.labelled_by(label.id);
    // What is typed takes the place of what was filled in.
    select_on_arrival(ui, &response, text);
    let is_entered = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if is_entered {
        // If the form stays, there is something to change in it.
        response.request_focus();
    }
    is_entered
}

#[cfg(test)]
mod tests;
