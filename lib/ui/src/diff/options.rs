use crate::{
    env::Env,
    icon::Icon,
    widget::{icon_button, outline_boxes},
};
use egui::{Grid, Popup, PopupCloseBehavior, Slider, Ui};
use gitgrs_settings::{Bounded, DiffPreferences, DiffText, TextDiffMode};

/// Draw the button behind which the user chooses how the changes of a commit are shown.
pub(crate) fn show_options(ui: &mut Ui, env: &Env<'_>) {
    let button = icon_button(ui, Icon::Sliders, "View options", env.theme);
    let mut options = env.preferences.diff;
    Popup::menu(&button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            outline_boxes(ui);
            choose(ui, &mut options);
        });
    if options != env.preferences.diff {
        let preferences = &env.files.preferences;
        preferences.update(move |preferences| preferences.diff = options);
    }
}

/// Draw the button behind which the user chooses how the changes to commit are shown.
pub(crate) fn show_staging_options(ui: &mut Ui, env: &Env<'_>) {
    let button = icon_button(ui, Icon::Sliders, "View options", env.theme);
    let mut options = env.preferences.staging;
    Popup::menu(&button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            outline_boxes(ui);
            choose_mode(ui, &mut options.mode);
            ui.separator();
            choose_text(ui, &mut options.text);
        });
    if options != env.preferences.staging {
        let preferences = &env.files.preferences;
        preferences.update(move |preferences| preferences.staging = options);
    }
}

fn choose(ui: &mut Ui, options: &mut DiffPreferences) {
    choose_mode(ui, &mut options.mode);
    ui.separator();
    choose_text(ui, &mut options.text);
    ui.separator();
    ui.checkbox(&mut options.show_whole_file, "Show the whole file");
    let label = "Show the whole message";
    ui.checkbox(&mut options.show_whole_message, label);
    ui.checkbox(&mut options.ignore_whitespace, "Ignore whitespace");
    let label = "Mark what changed within a line";
    ui.checkbox(&mut options.mark_within_lines, label);
}

fn choose_mode(ui: &mut Ui, mode: &mut TextDiffMode) {
    ui.horizontal(|ui| {
        ui.radio_value(mode, TextDiffMode::Unified, "One column");
        ui.radio_value(mode, TextDiffMode::Split, "Two columns");
    });
}

fn choose_text(ui: &mut Ui, text: &mut DiffText) {
    Grid::new("diff text").num_columns(2).show(ui, |ui| {
        choose_number(ui, "Lines around a change", &mut text.context_lines);
        choose_number(ui, "Tab width", &mut text.tab_width);
    });
    ui.checkbox(&mut text.wrap, "Wrap long lines");
}

fn choose_number<const MIN: u32, const MAX: u32>(
    ui: &mut Ui,
    label: &str,
    number: &mut Bounded<MIN, MAX>,
) {
    let label = ui.label(label);
    let mut chosen = number.get();
    let slider = ui.add(Slider::new(&mut chosen, MIN..=MAX));
    slider.labelled_by(label.id);
    *number = Bounded::new(chosen);
    ui.end_row();
}
