use super::{Choice, Confirm, Dialog, Step, show_buttons};
use crate::{
    env::{Effect, Env},
    operation::Sequel,
};
use egui::{Key, Label, Modifiers, Ui};

/// Asks whether to go on.
pub(crate) struct Question {
    title: String,
    text: String,
    confirm: Confirm<'static>,
    sequel: Option<Sequel>,
}

impl Question {
    pub(crate) fn new(title: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            confirm: Confirm {
                label: "Continue",
                is_enabled: true,
                is_destructive: false,
            },
            sequel: None,
        }
    }

    /// What happens if the answer is yes, and the button that says so.
    pub(crate) fn then(
        mut self,
        label: &'static str,
        sequel: impl FnOnce(&mut Env<'_>) + Send + 'static,
    ) -> Self {
        self.confirm.label = label;
        self.sequel = Some(Box::new(sequel));
        self
    }

    /// Warn that something is lost. Enter does not confirm such a question.
    pub(crate) fn destructive(mut self) -> Self {
        self.confirm.is_destructive = true;
        self
    }

    pub(crate) fn ask(self, env: &mut Env<'_>) {
        env.emit(Effect::Show(Box::new(self)));
    }
}

impl Dialog for Question {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.add(Label::new(&self.text).wrap());
        let clicked = show_buttons(ui, env, self.confirm);
        let has_focus = ui.memory(|memory| memory.focused().is_some());
        let is_default = !self.confirm.is_destructive && !has_focus;
        let is_entered =
            is_default && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        match clicked.or(is_entered.then_some(Choice::Confirm)) {
            None => return Step::Stay,
            Some(Choice::Cancel) => {}
            Some(Choice::Confirm) => {
                if let Some(sequel) = self.sequel.take() {
                    sequel(env);
                }
            }
        }
        Step::Close
    }
}
