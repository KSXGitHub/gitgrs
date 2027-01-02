//! Where a click on a link leads.

use crate::{
    bidi::fixed_field,
    dialog::{Dialog, FIRST_FIELD, Step, focus_once, select_on_arrival, show_close_button},
    env::{Effect, Env, WindowCommand},
    widget::accent_button,
};
use egui::{Color32, Key, TextStyle, Ui};
use gitgrs_text::{mail_uri, recipient};

/// The width of the field for a short address.
const LEAST_WIDTH: f32 = 380.0;
/// What a button needs for its text.
const BUTTON_WIDTH: f32 = 176.0;

/// Open a link. One to an e-mail address shows the address first.
pub(crate) fn follow(target: String, env: &mut Env<'_>) {
    match recipient(&target) {
        Some(address) => show(address, env),
        None => env.command(WindowCommand::OpenUri(target)),
    }
}

/// Offer to copy an e-mail address, or to write to it.
pub(crate) fn show(address: String, env: &mut Env<'_>) {
    env.emit(Effect::Show(Box::new(MailDialog {
        address,
        is_new: true,
        is_copied: false,
    })));
}

struct MailDialog {
    address: String,
    is_new: bool,
    is_copied: bool,
}

/// What the user wants to do with the address.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    Copy,
    Write,
}

impl MailDialog {
    /// The width that shows all of the address, if there is so much.
    fn width(&self, ui: &Ui) -> f32 {
        let font = TextStyle::Body.resolve(ui.style());
        let text = ui
            .painter()
            .layout_no_wrap(self.address.clone(), font, Color32::default());
        let margin = 2.0 * ui.spacing().button_padding.x + 8.0;
        let width = text.size().x + margin;
        width.max(LEAST_WIDTH).min(ui.available_width())
    }

    /// Draw the address in a field. Returns whether Enter was pressed there.
    fn show_address(&mut self, ui: &mut Ui) -> bool {
        focus_once(ui, &mut self.is_new, *FIRST_FIELD);
        let field = fixed_field(ui, &self.address, *FIRST_FIELD, |field| {
            field.desired_width(f32::INFINITY)
        });
        select_on_arrival(ui, &field, &self.address);
        let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if is_entered {
            field.request_focus();
        }
        is_entered
    }

    fn show_copy(&self, ui: &mut Ui, env: &Env<'_>) -> Option<Action> {
        // The address is in the clipboard as soon as the button says so.
        let label = if self.is_copied {
            "Copied"
        } else {
            "Copy the email address"
        };
        let button = accent_button(ui, label, env.theme.surface.accent, env.theme);
        button.clicked().then_some(Action::Copy)
    }
}

fn show_write(ui: &mut Ui) -> Option<Action> {
    let button = ui.button("Open the email client");
    button.clicked().then_some(Action::Write)
}

impl Dialog for MailDialog {
    fn title(&self) -> String {
        "Email address".to_owned()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(self.width(ui));
        let is_entered = self.show_address(ui);
        let is_wide = ui.available_width() >= 2.0 * BUTTON_WIDTH;
        let action = ui.columns(if is_wide { 2 } else { 1 }, |columns| {
            let mut action = None;
            if let Some(ui) = columns.first_mut() {
                action = ui
                    .vertical_centered_justified(|ui| self.show_copy(ui, env))
                    .inner;
            }
            if let Some(ui) = columns.last_mut() {
                let write = ui.vertical_centered_justified(show_write).inner;
                action = action.or(write);
            }
            action
        });
        let is_closed = show_close_button(ui);
        match action.or(is_entered.then_some(Action::Copy)) {
            None if is_closed => Step::Close,
            None => Step::Stay,
            Some(Action::Copy) => {
                env.emit(Effect::CopyText(self.address.clone()));
                self.is_copied = true;
                Step::Stay
            }
            Some(Action::Write) => {
                env.command(WindowCommand::OpenUri(mail_uri(&self.address)));
                Step::Close
            }
        }
    }
}

#[cfg(test)]
mod tests;
