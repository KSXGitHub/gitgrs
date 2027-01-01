use super::{Page, change};
use crate::notice::sentence;
use egui::{ComboBox, RichText, TextEdit};
use gitgrs_git::Timestamp;
use gitgrs_text::{DateFormat, PREDEFINED_DATE_FORMATS};

/// Chooses how dates are written.
pub(super) struct DateFormatPicker {
    is_custom: bool,
    /// What is in the field for a custom format, which may be wrong.
    custom: String,
    /// The time that the examples show.
    now: Timestamp,
}

fn example(pattern: &str, now: Timestamp) -> Result<String, String> {
    let format = DateFormat::try_from(pattern.to_owned()).map_err(|error| error.to_string())?;
    let text = format.write(now.seconds, now.offset_seconds);
    if text.trim().is_empty() {
        return Err("nothing would be shown".to_owned());
    }
    Ok(text)
}

fn set_date_format(page: &Page<'_, '_>, pattern: String) {
    change(page.env, pattern, |preferences, pattern| {
        preferences.commit.date_format = pattern;
    });
}

impl DateFormatPicker {
    pub(super) fn new(current: &str) -> Self {
        Self {
            is_custom: !PREDEFINED_DATE_FORMATS.contains(&current),
            custom: current.to_owned(),
            now: Timestamp::now_here(),
        }
    }

    pub(super) fn show(&mut self, page: &mut Page<'_, '_>) {
        let current = page.env.preferences.commit.date_format.clone();
        let is_predefined = page.ui.radio(!self.is_custom, "One of these formats");
        if is_predefined.clicked() {
            self.is_custom = false;
            if !PREDEFINED_DATE_FORMATS.contains(&current.as_str()) {
                set_date_format(page, DateFormat::default().to_string());
            }
        }
        page.only_if(!self.is_custom, |page| self.show_predefined(page, &current));
        let is_custom = page.ui.radio(self.is_custom, "Another format");
        if is_custom.clicked() && !self.is_custom {
            self.is_custom = true;
            self.custom = current;
        }
        if self.is_custom {
            self.show_custom(page);
        }
    }

    fn show_predefined(&self, page: &mut Page<'_, '_>, current: &str) {
        let shown = |pattern: &str| example(pattern, self.now).unwrap_or_else(|error| error);
        let selected = if self.is_custom {
            String::new()
        } else {
            shown(current)
        };
        let mut chosen = current;
        ComboBox::from_id_salt("date formats")
            .width(300.0)
            .selected_text(selected)
            .show_ui(page.ui, |ui| {
                for pattern in PREDEFINED_DATE_FORMATS {
                    ui.selectable_value(&mut chosen, *pattern, shown(pattern));
                }
            });
        if chosen != current {
            set_date_format(page, chosen.to_owned());
        }
    }

    fn show_custom(&mut self, page: &mut Page<'_, '_>) {
        let field = TextEdit::singleline(&mut self.custom).desired_width(300.0);
        let field = page.ui.add(field);
        match example(&self.custom, self.now) {
            Ok(text) => {
                page.note(&format!("It is now {text}"));
                if field.changed() {
                    set_date_format(page, self.custom.clone());
                }
            }
            Err(reason) => {
                let text = format!("This is no format for a date: {reason}");
                let text = RichText::new(sentence(&text)).color(page.env.theme.ink.error);
                page.ui.add(egui::Label::new(text).wrap());
            }
        }
        page.note("%Y is the year, %m the month, %d the day, %H the hour, %M the minute");
    }
}
