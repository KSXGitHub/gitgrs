use super::Asked;
use crate::{notice::sentence, widget::context_menu_under};
use egui::{Label, Rect, Response, RichText, Ui};
use gitgrs_spelling::Language;

/// How wide an explanation gets before it is wrapped.
const MOST_WIDTH: f32 = 320.0;

/// What the menu of the message shows.
pub(super) struct MenuState<'state> {
    pub(super) is_on: bool,
    /// The language that the preferences name.
    pub(super) wanted: Option<&'state str>,
    pub(super) languages: &'state [Language],
    pub(super) problem: Option<&'state str>,
    pub(super) asked: Option<&'state Asked>,
}

/// What was chosen from the menu.
pub(super) enum Choice {
    Replace(String),
    /// Add the word to the dictionary.
    Learn(String),
    Check(bool),
    /// Use the dictionary of this language, or the one that fits the desktop.
    Language(Option<String>),
}

impl MenuState<'_> {
    /// Whether there is a menu. There is none without a dictionary.
    pub(super) fn is_offered(&self) -> bool {
        !(self.is_on && self.languages.is_empty())
    }

    /// Draw the menu if it is open, under `place` if the keyboard has opened it.
    pub(super) fn show(&self, response: &Response, place: Rect) -> Option<Choice> {
        if !self.is_offered() {
            return None;
        }
        let mut choice = None;
        context_menu_under(response, place, |ui| {
            if let Some(asked) = self.asked {
                choice = show_word(ui, asked);
                ui.separator();
            }
            let mut is_on = self.is_on;
            if ui.checkbox(&mut is_on, "Check spelling").clicked() {
                choice = Some(Choice::Check(is_on));
                ui.close();
            }
            if self.is_on {
                choice = self.show_languages(ui).or(choice.take());
            }
        });
        choice
    }

    fn show_languages(&self, ui: &mut Ui) -> Option<Choice> {
        let mut choice = None;
        if let Some(problem) = self.problem {
            let problem = RichText::new(sentence(problem)).color(ui.visuals().error_fg_color);
            ui.set_max_width(MOST_WIDTH);
            ui.add(Label::new(problem).wrap());
        }
        ui.menu_button("Language", |ui| {
            if ui
                .radio(self.wanted.is_none(), "That of the desktop")
                .clicked()
            {
                choice = Some(Choice::Language(None));
                ui.close();
            }
            for language in self.languages {
                let name = language.to_string();
                let is_wanted = self.wanted == Some(name.as_str());
                if ui.radio(is_wanted, &name).clicked() {
                    choice = Some(Choice::Language(Some(name)));
                    ui.close();
                }
            }
        });
        choice
    }
}

fn show_word(ui: &mut Ui, asked: &Asked) -> Option<Choice> {
    let mut choice = None;
    for suggestion in &asked.suggestions {
        if ui.button(RichText::new(suggestion).strong()).clicked() {
            choice = Some(Choice::Replace(suggestion.clone()));
        }
    }
    if asked.suggestions.is_empty() {
        let text = if asked.suggesting.is_some() {
            "Looking for suggestions…"
        } else {
            "No suggestions"
        };
        ui.label(RichText::new(text).weak());
    }
    ui.separator();
    if ui.button("Add to dictionary").clicked() {
        choice = Some(Choice::Learn(asked.text.clone()));
    }
    choice
}
