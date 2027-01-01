use super::{Page, date_format::DateFormatPicker, spelling::SpellingPicker};
use gitgrs_settings::{Bounded, Margin, Preferences};

pub(super) fn show(
    page: &mut Page<'_, '_>,
    date_format: &mut DateFormatPicker,
    spelling: &mut SpellingPicker,
) {
    let commit = &page.env.preferences.commit;
    page.section("Commit message", |page| {
        page.check("Show markup", commit.show_markup, |preferences, is_on| {
            preferences.commit.show_markup = is_on
        });
        page.only_if(commit.show_markup, |page| {
            show_margin(
                page,
                "Mark what is too long for the subject",
                commit.subject_margin,
                |preferences| &mut preferences.commit.subject_margin,
            );
            show_margin(
                page,
                "Mark what is too long for the other lines",
                commit.body_margin,
                |preferences| &mut preferences.commit.body_margin,
            );
        });
        spelling.show(page);
    });
    page.section("Earlier messages to remember", |page| {
        page.number(
            "messages at most, or 0 for all",
            commit.message_count,
            |preferences, count| preferences.commit.message_count = count,
        );
        page.number("days at most", commit.message_days, |preferences, days| {
            preferences.commit.message_days = days
        });
    });
    page.section("Dates in the details of a commit", |page| {
        date_format.show(page);
    });
}

type Find = fn(&mut Preferences) -> &mut Margin;

fn show_margin(page: &mut Page<'_, '_>, label: &str, margin: Margin, find: Find) {
    let env = page.env;
    let set = move |margin: Margin| {
        env.files
            .preferences
            .update(move |preferences| *find(preferences) = margin);
    };
    page.ui.horizontal(|ui| {
        let mut changed = margin;
        let mut column = margin.column.get();
        let is_toggled = ui.checkbox(&mut changed.is_shown, label).changed();
        let field = egui::DragValue::new(&mut column)
            .range(1..=160)
            .suffix(" characters");
        let is_moved = ui.add_enabled(changed.is_shown, field).changed();
        changed.column = Bounded::new(column);
        if is_toggled || is_moved {
            set(changed);
        }
    });
}
