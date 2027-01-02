//! Underlines the words of the message that no dictionary has.

use crate::{
    bidi::hit,
    env::Env,
    widget::{open_context_menu, take_focus_back},
};
use egui::{Rect, Ui, text_edit::TextEditOutput};
use gitgrs_settings::PersonalWords;
use gitgrs_spelling::{Dictionary, Language};
use gitgrs_worker::Task;
use menu::{Choice, MenuState};
use std::{collections::HashMap, convert::Infallible, mem, sync::Arc};
use view::{Passage, VisibleRows, Word, paint};

mod menu;
mod view;

const MOST_SUGGESTIONS: usize = 5;
/// How many words to remember the answer for.
const MOST_VERDICTS: usize = 50_000;
/// How many words tell which language a message is in.
const TELLING_WORDS: usize = 4;

/// What a job has found out about the dictionaries.
struct Loaded {
    languages: Vec<Language>,
    dictionary: Option<Arc<Dictionary>>,
    /// Why the dictionary that is there cannot be used.
    problem: Option<String>,
}

/// What is known about the spelling of a message.
#[derive(Default)]
pub(super) struct Spelling {
    /// The language that the preferences named when the dictionary was looked for. Nothing if
    /// none was looked for yet.
    wanted: Option<Option<String>>,
    loading: Option<Task<Loaded, Infallible>>,
    loaded: Option<Loaded>,
    /// Whether the dictionary has a word.
    verdicts: HashMap<String, bool>,
    checking: Option<Checking>,
    passage: Passage,
    /// Where the cursor was after the last change. The word there is not complete yet.
    typed_at: Option<usize>,
    asked: Option<Asked>,
    /// Where the cursor was when the keyboard opened the menu.
    menu_place: Option<Rect>,
}

/// Words that a job looks up.
struct Checking {
    words: Vec<String>,
    job: Task<Vec<bool>, Infallible>,
}

/// The word that the menu is about.
struct Asked {
    word: Word,
    text: String,
    suggesting: Option<Task<Vec<String>, Infallible>>,
    suggestions: Vec<String>,
}

fn load(wanted: Option<&str>, env: &Env<'_>) -> Task<Loaded, Infallible> {
    let places = env.user.dictionaries.clone();
    let wanted = wanted.and_then(Language::named);
    env.spawner.spawn(move |_, _| {
        let installed = places.installed();
        let chosen = places.choose(&installed, wanted.as_ref());
        let (dictionary, problem) = match chosen.map(Dictionary::load) {
            None => (None, None),
            Some(Ok(dictionary)) => (Some(Arc::new(dictionary)), None),
            Some(Err(error)) => (None, Some(error.to_string())),
        };
        let languages = installed.into_iter().map(|installed| installed.language);
        Ok(Loaded {
            languages: languages.collect(),
            dictionary,
            problem,
        })
    })
}

impl Spelling {
    fn dictionary(&self) -> Option<&Arc<Dictionary>> {
        self.loaded.as_ref()?.dictionary.as_ref()
    }

    /// Load the dictionary that the preferences ask for, and take over what the jobs found.
    fn update(&mut self, env: &Env<'_>) {
        let preferences = &env.preferences.commit;
        if !preferences.check_spelling {
            *self = Self::default();
            return;
        }
        let wanted = &preferences.spelling_language;
        if self.wanted.as_ref() != Some(wanted) {
            *self = Self {
                wanted: Some(wanted.clone()),
                loading: Some(load(wanted.as_deref(), env)),
                // The menu goes on offering the languages.
                loaded: self.loaded.take().map(|loaded| Loaded {
                    dictionary: None,
                    ..loaded
                }),
                ..Self::default()
            };
        }
        if let Some(result) = self.loading.as_mut().and_then(Task::poll) {
            self.loading = None;
            self.loaded = Some(result.unwrap_or_else(|failure| Loaded {
                languages: Vec::new(),
                dictionary: None,
                problem: Some(failure.to_string()),
            }));
        }
        self.take_verdicts();
        if let Some(asked) = &mut self.asked {
            asked.poll();
        }
    }

    fn take_verdicts(&mut self) {
        let Some(result) = self
            .checking
            .as_mut()
            .and_then(|checking| checking.job.poll())
        else {
            return;
        };
        let words = self.checking.take().map(|checking| checking.words);
        let words = words.unwrap_or_default();
        // A dictionary that breaks the job says nothing about the words.
        let verdicts = result.unwrap_or_else(|_| vec![true; words.len()]);
        if self.verdicts.len() > MOST_VERDICTS {
            self.verdicts.clear();
        }
        self.verdicts.extend(words.into_iter().zip(verdicts));
    }

    /// Have the visible words looked up that were not yet.
    fn look_up(&mut self, text: &str, env: &Env<'_>) {
        if self.checking.is_some() {
            return;
        }
        let Some(dictionary) = self.dictionary().cloned() else {
            return;
        };
        let words = self.passage.words.iter().filter_map(|word| word.text(text));
        let unknown = words.filter(|word| !self.verdicts.contains_key(*word));
        let mut unknown: Vec<String> = unknown.map(ToOwned::to_owned).collect();
        unknown.sort_unstable();
        unknown.dedup();
        if unknown.is_empty() {
            return;
        }
        let words = unknown.clone();
        let job = env.spawner.spawn(move |cancel, _| {
            let words = words.iter().take_while(|_| !cancel.is_cancelled());
            Ok(words.map(|word| dictionary.knows(word)).collect())
        });
        self.checking = Some(Checking {
            words: unknown,
            job,
        });
    }

    fn is_wrong(&self, word: &Word, text: &str, personal: &PersonalWords) -> bool {
        let word = word.text(text).unwrap_or_default();
        let is_missing = self.verdicts.get(word).is_some_and(|is_known| !is_known);
        is_missing && !personal.contains(word)
    }

    /// Whether the message seems to be in another language than the dictionary, which the user
    /// did not choose. Every word would be underlined.
    fn is_foreign(&self, wrong: usize) -> bool {
        let is_chosen = self.wanted.as_ref().is_some_and(Option::is_some);
        let words = self.passage.words.len();
        !is_chosen && words >= TELLING_WORDS && wrong > words / 2
    }

    fn follow_cursor(&mut self, output: &TextEditOutput) {
        let cursor = output.cursor_range.map(|range| range.primary.index.0);
        if output.response.changed() {
            self.typed_at = cursor;
        } else if self.typed_at != cursor {
            self.typed_at = None;
        }
    }

    /// Underline what is wrong in the text that was just drawn, and show the menu of the
    /// field.
    pub(super) fn show(
        &mut self,
        ui: &Ui,
        text: &mut String,
        output: &TextEditOutput,
        wants_menu: bool,
        env: &Env<'_>,
    ) {
        self.update(env);
        let personal = env.files.words.get();
        if self.dictionary().is_some() {
            let clip = output.text_clip_rect.intersect(ui.clip_rect());
            let rows = VisibleRows::find(&output.galley, output.galley_pos, clip);
            self.passage.update(text, rows.characters.clone());
            self.look_up(text, env);
            self.follow_cursor(output);
            let typed_at = self.typed_at;
            let is_typed = |word: &&Word| typed_at.is_some_and(|cursor| word.touches(cursor));
            let words = self.passage.words.iter();
            let words = words.filter(|word| !is_typed(word));
            let mut wrong: Vec<&Word> = words
                .filter(|word| self.is_wrong(word, text, &personal))
                .collect();
            if self.is_foreign(wrong.len()) {
                wrong.clear();
            }
            let painter = ui.painter().with_clip_rect(clip);
            paint(&painter, &rows, &wrong, env.theme.ink.error);
        }
        let response = &output.response;
        let pointer = response.interact_pointer_pos();
        if response.secondary_clicked()
            && let Some(pointer) = pointer
        {
            let cursor = hit(&output.galley, pointer - output.galley_pos);
            self.ask(text, cursor.index.0, &personal, env);
        }
        if wants_menu
            && self.menu(env).is_offered()
            && let Some(range) = output.cursor_range
        {
            let place = output.galley.pos_from_cursor(range.primary);
            self.menu_place = Some(place.translate(output.galley_pos.to_vec2()));
            self.ask(text, range.primary.index.0, &personal, env);
            open_context_menu(ui, response.id, response);
        }
        let place = self.menu_place.unwrap_or(response.rect);
        let choice = self.menu(env).show(response, place);
        take_focus_back(ui, response.id);
        if let Some(choice) = choice {
            self.react(choice, ui, text, env);
        }
    }

    /// Look for suggestions if the word at a character is wrong.
    fn ask(&mut self, text: &str, cursor: usize, personal: &PersonalWords, env: &Env<'_>) {
        let words = self.passage.words.iter();
        let mut words = words.filter(|word| word.touches(cursor));
        let found = words.find(|word| self.is_wrong(word, text, personal));
        let asked = found.cloned().zip(self.dictionary().cloned());
        self.asked = asked.map(|(word, dictionary)| {
            let text = word.text(text).unwrap_or_default().to_owned();
            let wrong = text.clone();
            let suggest = move |_: &_, _: &_| Ok(dictionary.suggest(&wrong, MOST_SUGGESTIONS));
            Asked {
                word,
                text,
                suggesting: Some(env.spawner.spawn(suggest)),
                suggestions: Vec::new(),
            }
        });
    }

    fn menu<'state>(&'state self, env: &'state Env<'_>) -> MenuState<'state> {
        let loaded = self.loaded.as_ref();
        MenuState {
            is_on: env.preferences.commit.check_spelling,
            wanted: env.preferences.commit.spelling_language.as_deref(),
            languages: loaded.map(|loaded| &*loaded.languages).unwrap_or_default(),
            problem: loaded.and_then(|loaded| loaded.problem.as_deref()),
            asked: self.asked.as_ref(),
        }
    }

    fn react(&mut self, choice: Choice, ui: &Ui, text: &mut String, env: &Env<'_>) {
        let preferences = &env.files.preferences;
        match choice {
            Choice::Replace(suggestion) => {
                if let Some(asked) = mem::take(&mut self.asked) {
                    asked.replace(ui, text, &suggestion);
                }
            }
            Choice::Learn(word) => env.files.words.update(move |words| words.add(&word)),
            Choice::Check(is_on) => {
                preferences.update(move |preferences| preferences.commit.check_spelling = is_on);
            }
            Choice::Language(language) => preferences.update(move |preferences| {
                preferences.commit.spelling_language.clone_from(&language);
            }),
        }
    }
}

impl Asked {
    fn poll(&mut self) {
        if let Some(result) = self.suggesting.as_mut().and_then(Task::poll) {
            self.suggesting = None;
            self.suggestions = result.unwrap_or_default();
        }
    }

    /// Put the suggestion in the place of the word, unless something else is there by now.
    fn replace(&self, ui: &Ui, text: &mut String, suggestion: &str) {
        if self.word.text(text) != Some(&self.text) {
            return;
        }
        let Some((before, rest)) = text.split_at_checked(self.word.bytes.start) else {
            return;
        };
        let after = rest.strip_prefix(&*self.text).unwrap_or_default();
        *text = format!("{before}{suggestion}{after}");
        let length = suggestion.chars().count();
        super::move_cursor(ui, self.word.characters.start.saturating_add(length));
    }
}

#[cfg(test)]
mod tests;
