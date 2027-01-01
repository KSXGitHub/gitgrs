//! The dialog for the preferences. A change takes effect at once.

use crate::{
    dialog::{Dialog, Step, show_close_button},
    env::{Effect, Env, WindowCommand},
};
use date_format::DateFormatPicker;
use egui::{Button, CornerRadius, DragValue, RichText, ScrollArea, Ui, vec2};
use gitgrs_settings::{Bounded, Preferences};
use scheme::SchemeSample;
use spelling::SpellingPicker;

mod commit;
mod date_format;
mod diff;
mod general;
mod history;
mod interface;
mod scheme;
mod spelling;

const WIDTH: f32 = 620.0;
const HEIGHT: f32 = 520.0;
/// How far what is under a title is moved to the right.
const INDENT: f32 = 12.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Tab {
    #[default]
    General,
    Interface,
    History,
    Commit,
    Diff,
}

const TABS: [(Tab, &str); 5] = [
    (Tab::General, "General"),
    (Tab::Interface, "Interface"),
    (Tab::History, "History"),
    (Tab::Commit, "Commit"),
    (Tab::Diff, "Diff"),
];

struct PreferencesDialog {
    tab: Tab,
    date_format: DateFormatPicker,
    spelling: SpellingPicker,
    sample: SchemeSample,
}

pub(crate) fn show(env: &mut Env<'_>) {
    let dialog = PreferencesDialog {
        tab: Tab::default(),
        date_format: DateFormatPicker::new(&env.preferences.commit.date_format),
        spelling: SpellingPicker::new(env),
        sample: SchemeSample::default(),
    };
    env.command(WindowCommand::ListTextFonts);
    env.emit(Effect::Show(Box::new(dialog)));
}

/// The part of the dialog that the preferences on a tab are drawn in.
struct Page<'page, 'env> {
    ui: &'page mut Ui,
    env: &'page Env<'env>,
}

/// Keep another value of a preference.
fn change<Value: Clone + Send + 'static>(
    env: &Env<'_>,
    value: Value,
    set: fn(&mut Preferences, Value),
) {
    env.files
        .preferences
        .update(move |preferences| set(preferences, value.clone()));
}

impl Page<'_, '_> {
    /// Draw a title and what is under it.
    fn section(&mut self, title: &str, show: impl FnOnce(&mut Page<'_, '_>)) {
        let env = self.env;
        self.ui.add_space(6.0);
        self.ui.label(RichText::new(title).strong());
        self.ui.horizontal(|ui| {
            ui.add_space(INDENT);
            ui.vertical(|ui| show(&mut Page { ui, env }));
        });
        self.ui.add_space(6.0);
    }

    /// Draw what only matters while something is on.
    fn only_if(&mut self, is_on: bool, show: impl FnOnce(&mut Page<'_, '_>)) {
        let env = self.env;
        self.ui
            .add_enabled_ui(is_on, |ui| show(&mut Page { ui, env }));
    }

    /// Draw a remark.
    fn note(&mut self, text: &str) {
        let text = RichText::new(text).small().color(self.env.theme.ink.dim);
        self.ui.add(egui::Label::new(text).wrap());
    }

    fn check(&mut self, label: &str, value: bool, set: fn(&mut Preferences, bool)) {
        let mut value = value;
        if self.ui.checkbox(&mut value, label).changed() {
            change(self.env, value, set);
        }
    }

    fn number<const MIN: u32, const MAX: u32>(
        &mut self,
        label: &str,
        value: Bounded<MIN, MAX>,
        set: fn(&mut Preferences, Bounded<MIN, MAX>),
    ) {
        let env = self.env;
        self.ui.horizontal(|ui| {
            let mut number = value.get();
            let field = DragValue::new(&mut number).range(MIN..=MAX);
            let field = ui.add(field);
            let label = ui.label(label);
            if field.labelled_by(label.id).changed() {
                change(env, Bounded::new(number), set);
            }
        });
    }

    /// Draw one button for each value that the preference can have.
    fn choice<Value: Clone + PartialEq + Send + 'static>(
        &mut self,
        value: &Value,
        choices: &[(Value, &str)],
        set: fn(&mut Preferences, Value),
    ) {
        let env = self.env;
        self.ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            for (choice, label) in choices {
                let is_chosen = choice == value;
                if ui.radio(is_chosen, *label).clicked() && !is_chosen {
                    change(env, choice.clone(), set);
                }
            }
        });
    }
}

impl PreferencesDialog {
    fn show_tabs(&mut self, ui: &mut Ui, env: &Env<'_>) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = (ui.available_width() - 16.0) / 5.0;
            for (tab, name) in TABS {
                let is_current = tab == self.tab;
                let (fill, ink) = if is_current {
                    (env.theme.surface.accent, env.theme.ink.on_accent)
                } else {
                    (env.theme.surface.hovered, env.theme.ink.text)
                };
                let button = Button::new(RichText::new(name).color(ink))
                    .fill(fill)
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(width, 32.0));
                if ui.add(button).clicked() {
                    self.tab = tab;
                }
            }
        });
    }
}

impl Dialog for PreferencesDialog {
    fn title(&self) -> String {
        "Preferences".to_owned()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        ui.set_width(WIDTH);
        self.show_tabs(ui, env);
        let height = HEIGHT.min(ui.ctx().content_rect().height() - 220.0);
        ScrollArea::vertical()
            .id_salt(self.tab as u8)
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let page = &mut Page { ui, env };
                match self.tab {
                    Tab::General => general::show(page),
                    Tab::Interface => interface::show(page, &mut self.sample),
                    Tab::History => history::show(page),
                    Tab::Commit => commit::show(page, &mut self.date_format, &mut self.spelling),
                    Tab::Diff => diff::show(page),
                }
            });
        if show_close_button(ui) {
            return Step::Close;
        }
        Step::Stay
    }
}

#[cfg(test)]
mod tests;
