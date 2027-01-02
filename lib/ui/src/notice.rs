use crate::{
    bidi::copyable,
    env::{Effect, Env},
    icon::Icon,
    widget::icon_button,
};
use derive_more::Display;
use egui::{Align, Frame, Layout, Margin, RichText, TextWrapMode, Ui, vec2};
use gitgrs_change::ChangeError;
use gitgrs_git::MissingIdentity;
use gitgrs_text::{spell_controls, spell_controls_in_lines};
use std::{any::Any, fmt};

/// Something that went wrong, shown until it is closed.
#[derive(Clone, Debug, Display, Eq, PartialEq)]
#[display("{title}: {text}")]
pub(crate) struct Notice {
    pub(crate) title: String,
    pub(crate) text: String,
    pub(crate) remedy: Option<Remedy>,
    pub(crate) severity: Severity,
}

/// How bad something is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Severity {
    /// Something that the user asked for did not happen.
    Error,
    /// The program goes on, though not quite as it should.
    Warning,
}

/// The notices that the user has not closed yet.
#[derive(Default)]
pub(crate) struct Notices(Vec<Notice>);

impl Notices {
    /// Show a notice before the others, which come back once it is closed.
    pub(crate) fn push(&mut self, notice: Notice) {
        self.0.retain(|known| *known != notice);
        self.0.push(notice);
    }

    pub(crate) fn top(&self) -> Option<&Notice> {
        self.0.last()
    }

    pub(crate) fn close(&mut self) {
        self.0.pop();
    }

    /// Forget the failures with this title.
    pub(crate) fn settle(&mut self, title: &str) {
        let is_settled =
            |notice: &Notice| notice.severity == Severity::Error && notice.title == title;
        self.0.retain(|notice| !is_settled(notice));
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

/// What the user can do about a [`Notice`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Remedy {
    /// Say who they are.
    AuthorDetails,
}

/// The name or the e-mail address that an operation stopped for.
fn missing_identity(failure: &dyn Any) -> Option<MissingIdentity> {
    if let Some(ChangeError::MissingIdentity(missing)) = failure.downcast_ref() {
        return Some(*missing);
    }
    failure.downcast_ref().copied()
}

/// The text with a capital letter at the start, unless it starts with an address or a path.
pub(crate) fn sentence(text: &str) -> String {
    let word = text.split_whitespace().next().unwrap_or_default();
    let is_plain = |letter: char| letter.is_alphabetic() || "-',".contains(letter);
    if !word.chars().all(is_plain) {
        return text.to_owned();
    }
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters.clone()).collect()
}

impl Notice {
    pub(crate) fn error(title: impl Into<String>, failure: &(impl fmt::Display + 'static)) -> Self {
        let text = sentence(&failure.to_string());
        if missing_identity(failure).is_some() {
            return Self {
                title: "Missing author details".to_owned(),
                text,
                remedy: Some(Remedy::AuthorDetails),
                severity: Severity::Error,
            };
        }
        Self {
            title: title.into(),
            text,
            remedy: None,
            severity: Severity::Error,
        }
    }

    pub(crate) fn warning(
        title: impl Into<String>,
        reason: &(impl fmt::Display + 'static),
    ) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(title, reason)
        }
    }

    /// Draw the button that leads to what the user can do, if there is something.
    pub(crate) fn show_remedy(&self, ui: &mut Ui, env: &mut Env<'_>) {
        if self.remedy == Some(Remedy::AuthorDetails) && ui.button("Author details…").clicked() {
            env.emit(Effect::ShowAuthorDetails);
        }
    }

    /// Draw the message across the top of the window. Returns whether it was closed.
    pub(crate) fn show(&self, ui: &mut Ui, env: &mut Env<'_>) -> bool {
        let colour = match self.severity {
            Severity::Error => env.theme.ink.error,
            Severity::Warning => env.theme.ink.warning,
        };
        let frame = Frame::new()
            .fill(colour.gamma_multiply(0.2))
            .inner_margin(Margin::symmetric(12, 8));
        let show = |ui: &mut Ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
            Icon::Error.paint(ui.painter(), rect, colour);
            let layout = Layout::right_to_left(Align::Center);
            ui.with_layout(layout, |ui| {
                let is_closed = icon_button(ui, Icon::Close, "Close", env.theme).clicked();
                self.show_remedy(ui, env);
                ui.with_layout(Layout::top_down(Align::Min), |ui| self.show_text(ui));
                is_closed
            })
            .inner
        };
        frame.show(ui, |ui| ui.horizontal(show).inner).inner
    }

    fn show_text(&self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        copyable(
            ui,
            RichText::new(spell_controls(&self.title)).strong(),
            TextWrapMode::Extend,
        );
        if !self.text.is_empty() {
            let text = spell_controls_in_lines(&self.text);
            copyable(ui, RichText::new(text).small(), TextWrapMode::Wrap);
        }
    }
}

#[cfg(test)]
mod tests;
