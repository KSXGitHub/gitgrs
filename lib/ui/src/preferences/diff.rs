use super::{Page, interface::DIFF_MODES};
use gitgrs_settings::{DiffText, Preferences};

pub(super) fn show(page: &mut Page<'_, '_>) {
    let preferences = page.env.preferences;
    let diff = &preferences.diff;
    page.section("In the history", |page| {
        page.choice(&diff.mode, &DIFF_MODES, |preferences, mode| {
            preferences.diff.mode = mode;
        });
        show_text(page, diff.text, |preferences| &mut preferences.diff.text);
        page.check(
            "Ignore changes of white space",
            diff.ignore_whitespace,
            |preferences, is_on| preferences.diff.ignore_whitespace = is_on,
        );
        page.check(
            "Mark what changed within a line",
            diff.mark_within_lines,
            |preferences, is_on| preferences.diff.mark_within_lines = is_on,
        );
        page.check(
            "Show the whole file",
            diff.show_whole_file,
            |preferences, is_on| preferences.diff.show_whole_file = is_on,
        );
        page.check(
            "Show the whole message",
            diff.show_whole_message,
            |preferences, is_on| preferences.diff.show_whole_message = is_on,
        );
    });
    let staging = &preferences.staging;
    page.section("While choosing what to commit", |page| {
        page.choice(&staging.mode, &DIFF_MODES, |preferences, mode| {
            preferences.staging.mode = mode;
        });
        show_text(page, staging.text, |preferences| {
            &mut preferences.staging.text
        });
    });
}

type Find = fn(&mut Preferences) -> &mut DiffText;

fn show_text(page: &mut Page<'_, '_>, text: DiffText, find: Find) {
    let mut changed = text;
    let mut number = |label: &str, value: &mut u32, range: std::ops::RangeInclusive<u32>| {
        page.ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(value).range(range));
            ui.label(label);
        });
    };
    let mut lines = text.context_lines.get();
    let mut width = text.tab_width.get();
    number("unchanged lines around a change", &mut lines, 0..=12);
    number("columns for a tab", &mut width, 1..=16);
    changed.context_lines = lines.into();
    changed.tab_width = width.into();
    page.ui.checkbox(&mut changed.wrap, "Wrap long lines");
    if changed != text {
        page.env
            .files
            .preferences
            .update(move |preferences| *find(preferences) = changed);
    }
}
