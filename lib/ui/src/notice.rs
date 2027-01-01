use crate::{env::Env, icon::Icon, widget::icon_button};
use derive_more::Display;
use egui::{Align, Frame, Label, Layout, Margin, RichText, Ui, vec2};
use std::fmt;

/// Something that went wrong, shown until it is closed.
#[derive(Clone, Debug, Display, Eq, PartialEq)]
#[display("{title}: {text}")]
pub(crate) struct Notice {
    pub(crate) title: String,
    pub(crate) text: String,
}

/// The text with a capital letter at the start.
pub(crate) fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters.clone()).collect()
}

impl Notice {
    pub(crate) fn error(title: impl Into<String>, text: &impl fmt::Display) -> Self {
        Self {
            title: title.into(),
            text: sentence(&text.to_string()),
        }
    }

    /// Draw the message across the top of the window. Returns whether it was closed.
    pub(crate) fn show(&self, ui: &mut Ui, env: &Env<'_>) -> bool {
        let colour = env.theme.ink.error;
        let frame = Frame::new()
            .fill(colour.gamma_multiply(0.2))
            .inner_margin(Margin::symmetric(12, 8));
        let show = |ui: &mut Ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
            Icon::Error.paint(ui.painter(), rect, colour);
            let layout = Layout::right_to_left(Align::Center);
            ui.with_layout(layout, |ui| {
                let is_closed = icon_button(ui, Icon::Close, "Close", env.theme).clicked();
                ui.with_layout(Layout::top_down(Align::Min), |ui| self.show_text(ui));
                is_closed
            })
            .inner
        };
        frame.show(ui, |ui| ui.horizontal(show).inner).inner
    }

    fn show_text(&self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add(Label::new(RichText::new(&self.title).strong()).selectable(true));
        if !self.text.is_empty() {
            ui.add(
                Label::new(RichText::new(&self.text).small())
                    .selectable(true)
                    .wrap(),
            );
        }
    }
}
