//! What the user has to answer before going on.

pub(crate) use form::{FIRST_FIELD, Form, FormDialog, Readiness, SECRET_FIELD, text_field};
pub(crate) use name_draft::NameDraft;
pub(crate) use question::Question;

use crate::{env::Env, notice::Notice};
use egui::{
    Align, Button, Context, Frame, Id, Label, Layout, Margin, Modal, RichText, Ui,
    text_edit::TextEditState, vec2,
};

mod form;
mod name_draft;
mod question;

/// Something on top of the window that keeps the rest of it from being used.
pub(crate) trait Dialog {
    fn title(&self) -> String;

    /// Draw what is under the title, and say whether the dialog is done.
    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step;

    /// Say whether the dialog goes away when the user wants to leave it without a button.
    fn leave(&mut self, _by: Exit, _env: &mut Env<'_>) -> Step {
        Step::Close
    }
}

/// How the user leaves a dialog without one of its buttons.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Exit {
    Escape,
    /// A click on what is behind the dialog.
    ClickBeside,
    /// The window closes, whatever the dialog says.
    Window,
}

/// Whether a dialog stays.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Stay,
    Close,
}

/// The button that a dialog is there for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Confirm<'label> {
    pub(crate) label: &'label str,
    pub(crate) is_enabled: bool,
    /// Whether something is lost by it.
    pub(crate) is_destructive: bool,
}

/// What was clicked at the bottom of a dialog.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Choice {
    Cancel,
    Confirm,
}

/// Draw the dialog that is on top, and drop it once it is done.
pub(crate) fn show_top(dialogs: &mut Vec<Box<dyn Dialog>>, ui: &Ui, env: &mut Env<'_>) {
    let Some(mut dialog) = dialogs.pop() else {
        return;
    };
    let id = Id::unique("dialog").with(dialogs.len());
    let frame = Frame::popup(ui.style()).inner_margin(Margin::same(18));
    let modal = Modal::new(id).frame(frame).show(ui.ctx(), |ui| {
        ui.set_min_width(360.0);
        ui.set_max_width((ui.ctx().content_rect().width() - 80.0).min(720.0));
        ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
        // The border that the rest of the window has is hard to see on a dialog.
        let border = env.theme.ink.dim.gamma_multiply(0.5);
        ui.visuals_mut().widgets.inactive.bg_stroke.color = border;
        ui.heading(dialog.title());
        dialog.show(ui, env)
    });
    let by = if modal.backdrop_response.clicked() {
        Exit::ClickBeside
    } else {
        Exit::Escape
    };
    let stays =
        modal.inner == Step::Stay && (!modal.should_close() || dialog.leave(by, env) == Step::Stay);
    if stays {
        dialogs.push(dialog);
    }
}

/// Forget where the cursor was in the fields that dialogs have in common, and what was in
/// them, which may have been a password.
pub(crate) fn forget_fields(context: &Context) {
    for field in [*FIRST_FIELD, *SECRET_FIELD] {
        TextEditState::default().store(context, field);
    }
}

/// Put the focus in a field once, when a dialog opens.
pub(crate) fn focus_once(ui: &Ui, is_new: &mut bool, field: Id) {
    // A dialog is measured before it is drawn, and no field can have the focus until then.
    if *is_new && !ui.is_sizing_pass() {
        *is_new = false;
        ui.memory_mut(|memory| memory.request_focus(field));
    }
}

/// Draw the buttons at the bottom of a dialog.
pub(crate) fn show_buttons(ui: &mut Ui, env: &Env<'_>, confirm: Confirm<'_>) -> Option<Choice> {
    show_named_buttons(ui, env, confirm, "Cancel")
}

/// Draw the buttons at the bottom of a dialog, whose other button is not called “Cancel”.
pub(crate) fn show_named_buttons(
    ui: &mut Ui,
    env: &Env<'_>,
    confirm: Confirm<'_>,
    cancel: &str,
) -> Option<Choice> {
    let mut choice = None;
    ui.add_space(4.0);
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        if show_confirm(ui, env, confirm) {
            choice = Some(Choice::Confirm);
        }
        if ui.button(cancel).clicked() {
            choice = Some(Choice::Cancel);
        }
    });
    choice
}

/// Draw a button that does what a dialog is there for. Returns whether it was clicked.
fn show_confirm(ui: &mut Ui, env: &Env<'_>, confirm: Confirm<'_>) -> bool {
    let fill = if confirm.is_destructive {
        env.theme.diff.removed_count
    } else {
        env.theme.surface.accent
    };
    let label = RichText::new(confirm.label).color(env.theme.ink.on_accent);
    ui.add_enabled(confirm.is_enabled, Button::new(label).fill(fill))
        .clicked()
}

/// Draw the button of a dialog that only shows something. Returns whether it was clicked.
pub(crate) fn show_close_button(ui: &mut Ui) -> bool {
    ui.add_space(4.0);
    let layout = Layout::right_to_left(Align::Min);
    ui.with_layout(layout, |ui| ui.button("Close").clicked())
        .inner
}

/// Say in a dialog what went wrong.
pub(crate) fn show_problem(ui: &mut Ui, env: &mut Env<'_>, notice: &Notice) {
    let text = RichText::new(notice.to_string()).color(env.theme.ink.error);
    ui.add(Label::new(text).selectable(true).wrap());
    notice.show_remedy(ui, env);
}
