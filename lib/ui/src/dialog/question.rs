use super::{Choice, Confirm, Dialog, Step, show_buttons, show_confirm};
use crate::{
    env::{Effect, Env},
    operation::Sequel,
};
use egui::{Align, Key, Label, Layout, Modifiers, Ui};
use gitgrs_text::spell_controls_in_lines;

/// Asks whether to go on.
pub(crate) struct Question {
    title: String,
    text: String,
    confirm: Confirm<'static>,
    sequel: Option<Sequel>,
    /// Something more drastic to do, and the button for it.
    drastic: Option<(&'static str, Sequel)>,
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
            drastic: None,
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

    /// Offer something that cannot be undone as well. Enter does not do that.
    pub(crate) fn or_even(
        mut self,
        label: &'static str,
        sequel: impl FnOnce(&mut Env<'_>) + Send + 'static,
    ) -> Self {
        self.drastic = Some((label, Box::new(sequel)));
        self
    }

    /// Draw the buttons. Returns what to do, which is nothing if the answer is no.
    fn show_answers(&mut self, ui: &mut Ui, env: &Env<'_>) -> Option<Option<Sequel>> {
        let Some((label, _)) = self.drastic else {
            return Some(match show_buttons(ui, env, self.confirm)? {
                Choice::Cancel => None,
                Choice::Confirm => self.sequel.take(),
            });
        };
        let drastic = Confirm {
            label,
            is_enabled: true,
            is_destructive: true,
        };
        ui.add_space(4.0);
        let show = |ui: &mut Ui| {
            if show_confirm(ui, env, self.confirm) {
                return Some(self.sequel.take());
            }
            if show_confirm(ui, env, drastic) {
                return Some(self.drastic.take().map(|(_, sequel)| sequel));
            }
            ui.button("Cancel").clicked().then_some(None)
        };
        let layout = Layout::right_to_left(Align::Min);
        ui.with_layout(layout, show).inner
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
        ui.add(Label::new(spell_controls_in_lines(&self.text)).wrap());
        let answer = self.show_answers(ui, env);
        let has_focus = ui.memory(|memory| memory.focused().is_some());
        let is_default = !self.confirm.is_destructive && !has_focus;
        let is_entered =
            is_default && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        let Some(sequel) = answer.or_else(|| is_entered.then(|| self.sequel.take())) else {
            return Step::Stay;
        };
        if let Some(sequel) = sequel {
            sequel(env);
        }
        Step::Close
    }
}
