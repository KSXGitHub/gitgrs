use super::{Page, change};
use crate::env::Env;
use egui::ComboBox;
use gitgrs_spelling::Language;
use gitgrs_text::spell_controls;
use gitgrs_worker::Task;
use std::convert::Infallible;

const OF_DESKTOP: &str = "The language of the desktop";

/// Chooses the dictionary for commit messages.
pub(super) struct SpellingPicker {
    searching: Option<Task<Vec<Language>, Infallible>>,
    /// The dictionaries that are installed, once the search is over.
    languages: Option<Vec<Language>>,
}

impl SpellingPicker {
    pub(super) fn new(env: &Env<'_>) -> Self {
        let places = env.user.dictionaries.clone();
        let search = move |_: &_, _: &_| {
            let installed = places.installed().into_iter();
            Ok(installed.map(|installed| installed.language).collect())
        };
        Self {
            searching: Some(env.spawner.spawn(search)),
            languages: None,
        }
    }

    pub(super) fn show(&mut self, page: &mut Page<'_, '_>) {
        if let Some(result) = self.searching.as_mut().and_then(Task::poll) {
            self.searching = None;
            self.languages = Some(result.unwrap_or_default());
        }
        let is_on = page.env.preferences.commit.check_spelling;
        page.check("Check the spelling", is_on, |preferences, is_on| {
            preferences.commit.check_spelling = is_on;
        });
        let languages = match &self.languages {
            None => return page.note("Looking for dictionaries…"),
            Some(languages) if languages.is_empty() => return page.note(&advice(page.env)),
            Some(languages) => languages,
        };
        page.only_if(is_on, |page| show_languages(page, languages));
    }
}

fn show_languages(page: &mut Page<'_, '_>, languages: &[Language]) {
    let wanted = &page.env.preferences.commit.spelling_language;
    let env = page.env;
    let choose = |language: Option<String>| {
        change(env, language, |preferences, language| {
            preferences.commit.spelling_language = language;
        });
    };
    let shown = wanted.as_deref().unwrap_or(OF_DESKTOP);
    let list = ComboBox::from_id_salt("spelling language").selected_text(shown);
    list.show_ui(page.ui, |ui| {
        if ui.selectable_label(wanted.is_none(), OF_DESKTOP).clicked() {
            choose(None);
        }
        for language in languages {
            let name = language.to_string();
            let is_wanted = wanted.as_ref() == Some(&name);
            if ui.selectable_label(is_wanted, &name).clicked() {
                choose(Some(name));
            }
        }
    });
}

/// What to do about a system without a dictionary.
fn advice(env: &Env<'_>) -> String {
    let places = env.user.dictionaries.directories().iter();
    let places: Vec<String> = places.map(|place| env.user.abbreviate(place)).collect();
    format!(
        "No dictionary is installed, so nothing is checked. The dictionaries of Hunspell are \
         looked for in {}.",
        spell_controls(&places.join(", ")),
    )
}
